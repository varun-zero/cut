//! Testable live audio playback & voiceover capture traits.
//! - Headless deterministic `MockAudioDevice` for CI/unit tests
//! - Optional real hardware device backend (`cpal`) behind `#[cfg(feature = "live-audio")]`

use crate::wav::write_wav_file;
use crate::{AudioBuffer, AudioError};
use cut_core::{AudioExportFormat, Command, CommandBus};
use std::path::Path;

/// Playback transport sink for streaming mixed audio buffers.
pub trait AudioPlaybackSink {
    fn device_name(&self) -> &str;
    fn sample_rate(&self) -> u32;
    fn start(&mut self) -> Result<(), AudioError>;
    fn push_samples(&mut self, buf: &AudioBuffer) -> Result<usize, AudioError>;
    fn stop(&mut self) -> Result<(), AudioError>;
    fn is_playing(&self) -> bool;
}

/// Capture source for voiceover microphone recording.
pub trait AudioCaptureSource {
    fn device_name(&self) -> &str;
    fn sample_rate(&self) -> u32;
    fn record(&mut self, duration_samples: usize) -> Result<AudioBuffer, AudioError>;
}

/// Deterministic mock audio device for headless CI testing of playback transport and voiceover recording.
pub struct MockAudioDevice {
    name: String,
    sample_rate: u32,
    playing: bool,
    played_chunks: Vec<AudioBuffer>,
    capture_fixture: AudioBuffer,
}

impl MockAudioDevice {
    #[must_use]
    pub fn new(name: impl Into<String>, capture_fixture: AudioBuffer) -> Self {
        Self {
            name: name.into(),
            sample_rate: capture_fixture.sample_rate,
            playing: false,
            played_chunks: Vec::new(),
            capture_fixture,
        }
    }

    #[must_use]
    pub fn played_chunks(&self) -> &[AudioBuffer] {
        &self.played_chunks
    }

    #[must_use]
    pub fn total_played_samples(&self) -> usize {
        self.played_chunks
            .iter()
            .map(AudioBuffer::num_samples)
            .sum()
    }
}

impl AudioPlaybackSink for MockAudioDevice {
    fn device_name(&self) -> &str {
        &self.name
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn start(&mut self) -> Result<(), AudioError> {
        self.playing = true;
        Ok(())
    }

    fn push_samples(&mut self, buf: &AudioBuffer) -> Result<usize, AudioError> {
        if !self.playing {
            return Err(AudioError::Device(
                "playback sink has not been started".to_string(),
            ));
        }
        let n = buf.num_samples();
        self.played_chunks.push(buf.clone());
        Ok(n)
    }

    fn stop(&mut self) -> Result<(), AudioError> {
        self.playing = false;
        Ok(())
    }

    fn is_playing(&self) -> bool {
        self.playing
    }
}

impl AudioCaptureSource for MockAudioDevice {
    fn device_name(&self) -> &str {
        &self.name
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn record(&mut self, duration_samples: usize) -> Result<AudioBuffer, AudioError> {
        if duration_samples == 0 {
            return Err(AudioError::Device(
                "capture duration_samples must be > 0".to_string(),
            ));
        }
        Ok(self.capture_fixture.slice(0, duration_samples))
    }
}

/// Parameters for recording a voiceover clip directly onto a timeline track.
#[derive(Debug, Clone)]
pub struct VoiceoverRecordRequest<'a> {
    pub track_id: &'a str,
    pub asset_id: Option<String>,
    pub output_wav_path: &'a Path,
    pub name: Option<String>,
    pub start_frame: u64,
    pub duration_frames: u64,
}

/// Record voiceover audio from any `AudioCaptureSource`, save it as a WAV asset on disk,
/// and commit `Command::RecordVoiceover` onto the timeline `CommandBus`.
pub fn record_voiceover_to_timeline(
    capture: &mut dyn AudioCaptureSource,
    bus: &mut CommandBus,
    req: VoiceoverRecordRequest<'_>,
) -> Result<(AudioBuffer, String), AudioError> {
    if req.duration_frames == 0 {
        return Err(AudioError::Device(
            "voiceover duration_frames must be >= 1".to_string(),
        ));
    }
    let sr = capture.sample_rate().max(1);
    let fps = bus.timeline.fps.max(1);
    let samples = ((req.duration_frames as f64) * f64::from(sr) / f64::from(fps))
        .round()
        .max(1.0) as usize;
    let recorded = capture.record(samples)?;
    write_wav_file(req.output_wav_path, &recorded, AudioExportFormat::Wav24)?;

    let summary = bus
        .execute(
            &Command::RecordVoiceover {
                track_id: req.track_id.to_string(),
                asset_id: req.asset_id,
                path: req.output_wav_path.to_string_lossy().into_owned(),
                name: req.name,
                start_frame: req.start_frame,
                duration_frames: req.duration_frames,
            },
            false,
        )
        .map_err(|e| AudioError::Core(format!("{}: {}", e.code, e.message)))?;

    Ok((recorded, summary))
}

#[cfg(feature = "live-audio")]
pub mod live {
    //! Optional real hardware playback and capture via `cpal` (enabled with `--features live-audio`).

    use super::{AudioCaptureSource, AudioPlaybackSink};
    use crate::{normalize_channel_planes, AudioBuffer, AudioError, INTERNAL_SAMPLE_RATE};
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    pub struct CpalPlaybackSink {
        device: cpal::Device,
        name: String,
        sample_rate: u32,
        playing: bool,
        queue: Arc<Mutex<std::collections::VecDeque<f32>>>,
        stream: Option<cpal::Stream>,
    }

    impl CpalPlaybackSink {
        pub fn default_output() -> Result<Self, AudioError> {
            let host = cpal::default_host();
            let device = host
                .default_output_device()
                .ok_or_else(|| AudioError::Device("no default cpal output device".into()))?;
            let name = device.name().unwrap_or_else(|_| "default-output".into());
            let cfg = device
                .default_output_config()
                .map_err(|e| AudioError::Device(e.to_string()))?;
            Ok(Self {
                device,
                name,
                sample_rate: cfg.sample_rate().0,
                playing: false,
                queue: Arc::new(Mutex::new(std::collections::VecDeque::new())),
                stream: None,
            })
        }
    }

    impl AudioPlaybackSink for CpalPlaybackSink {
        fn device_name(&self) -> &str {
            &self.name
        }

        fn sample_rate(&self) -> u32 {
            self.sample_rate
        }

        fn start(&mut self) -> Result<(), AudioError> {
            let cfg = self
                .device
                .default_output_config()
                .map_err(|e| AudioError::Device(e.to_string()))?;
            let queue = Arc::clone(&self.queue);
            let stream = self
                .device
                .build_output_stream(
                    &cfg.into(),
                    move |data: &mut [f32], _| {
                        if let Ok(mut q) = queue.lock() {
                            for sample in data.iter_mut() {
                                *sample = q.pop_front().unwrap_or(0.0);
                            }
                        }
                    },
                    |_err| {},
                    None,
                )
                .map_err(|e| AudioError::Device(e.to_string()))?;
            stream
                .play()
                .map_err(|e| AudioError::Device(e.to_string()))?;
            self.stream = Some(stream);
            self.playing = true;
            Ok(())
        }

        fn push_samples(&mut self, buf: &AudioBuffer) -> Result<usize, AudioError> {
            if !self.playing {
                return Err(AudioError::Device("cpal playback sink not started".into()));
            }
            let interleaved = buf.to_interleaved_f32();
            let n = buf.num_samples();
            if let Ok(mut q) = self.queue.lock() {
                q.extend(interleaved);
            }
            Ok(n)
        }

        fn stop(&mut self) -> Result<(), AudioError> {
            self.stream = None;
            self.playing = false;
            Ok(())
        }

        fn is_playing(&self) -> bool {
            self.playing
        }
    }

    pub struct CpalCaptureSource {
        device: cpal::Device,
        name: String,
        sample_rate: u32,
    }

    impl CpalCaptureSource {
        pub fn default_input() -> Result<Self, AudioError> {
            let host = cpal::default_host();
            let device = host
                .default_input_device()
                .ok_or_else(|| AudioError::Device("no default cpal input device".into()))?;
            let name = device.name().unwrap_or_else(|_| "default-input".into());
            let cfg = device
                .default_input_config()
                .map_err(|e| AudioError::Device(e.to_string()))?;
            Ok(Self {
                device,
                name,
                sample_rate: cfg.sample_rate().0,
            })
        }
    }

    impl AudioCaptureSource for CpalCaptureSource {
        fn device_name(&self) -> &str {
            &self.name
        }

        fn sample_rate(&self) -> u32 {
            self.sample_rate
        }

        fn record(&mut self, duration_samples: usize) -> Result<AudioBuffer, AudioError> {
            let cfg = self
                .device
                .default_input_config()
                .map_err(|e| AudioError::Device(e.to_string()))?;
            let channels = usize::from(cfg.channels());
            let sr = cfg.sample_rate().0.max(INTERNAL_SAMPLE_RATE.min(8_000));
            let target_total = duration_samples.saturating_mul(channels);
            let captured = Arc::new(Mutex::new(Vec::<f32>::with_capacity(target_total)));
            let cap_clone = Arc::clone(&captured);

            let stream = self
                .device
                .build_input_stream(
                    &cfg.into(),
                    move |data: &[f32], _| {
                        if let Ok(mut guard) = cap_clone.lock() {
                            if guard.len() < target_total {
                                let rem = target_total - guard.len();
                                guard.extend_from_slice(&data[..data.len().min(rem)]);
                            }
                        }
                    },
                    |_err| {},
                    None,
                )
                .map_err(|e| AudioError::Device(e.to_string()))?;
            stream
                .play()
                .map_err(|e| AudioError::Device(e.to_string()))?;
            let wait_ms = ((duration_samples as f64) * 1000.0 / f64::from(sr)).ceil() as u64 + 50;
            std::thread::sleep(Duration::from_millis(wait_ms));
            drop(stream);

            let raw = captured
                .lock()
                .map_err(|_| AudioError::Device("capture mutex poisoned".into()))?
                .clone();
            let frames = raw.len() / channels.max(1);
            let mut planes = vec![vec![0.0f32; frames]; channels.max(1)];
            for f in 0..frames {
                for (c, plane) in planes.iter_mut().enumerate() {
                    plane[f] = raw[f * channels + c];
                }
            }
            Ok(normalize_channel_planes(sr, planes))
        }
    }
}
