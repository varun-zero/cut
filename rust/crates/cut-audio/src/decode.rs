//! Multi-format pure-Rust audio decoder (`symphonia` 0.6 + `symphonia-opus` 0.1)
//! with high-quality sample-rate conversion to 48 kHz f32 planar (`rubato` 0.16),
//! frame-accurate audio seeking, and bounded LRU decoded-audio cache.

use crate::{normalize_channel_planes, AudioBuffer, AudioError, INTERNAL_SAMPLE_RATE};
use rubato::{FftFixedIn, Resampler};
use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::Time;

/// Telemetry for `BoundedAudioCache`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioCacheStats {
    pub max_bytes: usize,
    pub used_bytes: usize,
    pub cached_entries: usize,
    pub hits: u64,
    pub misses: u64,
    pub evictions: u64,
}

/// Pure-Rust multi-format audio decoder (WAV, MP3, FLAC, AAC, OGG Vorbis, Opus)
/// resampling cleanly to the internal 48 kHz f32 planar pipeline via `rubato`.
pub struct AudioDecoder;

impl AudioDecoder {
    fn build_codec_registry() -> CodecRegistry {
        let mut codecs = CodecRegistry::new();
        symphonia::default::register_enabled_codecs(&mut codecs);
        codecs.register_audio_decoder::<symphonia_opus::OpusDecoder>();
        codecs
    }

    /// Decode an entire audio file at its native sample rate into planar f32.
    pub fn decode_file_native(path: &Path) -> Result<AudioBuffer, AudioError> {
        Self::decode_file_window_native(path, None, None)
    }

    /// Decode an entire audio file and resample to 48 kHz (`INTERNAL_SAMPLE_RATE`) f32 planar.
    pub fn decode_file_to_48k(path: &Path) -> Result<AudioBuffer, AudioError> {
        let native = Self::decode_file_native(path)?;
        resample_to_rate(&native, INTERNAL_SAMPLE_RATE)
    }

    /// Frame-accurate audio seek & decode for `[start_frame, start_frame + duration_frames)` at `fps`,
    /// returned at 48 kHz (`INTERNAL_SAMPLE_RATE`) with exact sample length.
    pub fn decode_for_frames(
        path: &Path,
        start_frame: u64,
        duration_frames: u64,
        fps: u32,
    ) -> Result<AudioBuffer, AudioError> {
        let fps_f = f64::from(fps.max(1));
        let start_sec = (start_frame as f64) / fps_f;
        let dur_sec = (duration_frames as f64) / fps_f;
        let target_samples = (dur_sec * f64::from(INTERNAL_SAMPLE_RATE)).round() as usize;
        if target_samples == 0 {
            return Ok(AudioBuffer::silent(
                INTERNAL_SAMPLE_RATE,
                cut_core::AudioChannelLayout::Stereo,
                0,
            ));
        }

        // Seek slightly before target time (100 ms pre-roll) to handle codec priming frames accurately.
        let preroll_sec = 0.100f64.min(start_sec);
        let seek_sec = (start_sec - preroll_sec).max(0.0);
        let window_sec = dur_sec + preroll_sec + 0.150;

        let native = match Self::decode_file_window_native(path, Some(seek_sec), Some(window_sec)) {
            Ok(b) if b.num_samples() > 0 => b,
            _ => {
                // Fallback to full decode if container does not support timestamp seeking.
                let full = Self::decode_file_to_48k(path)?;
                let start_s = (start_sec * f64::from(INTERNAL_SAMPLE_RATE)).round() as usize;
                return Ok(full.slice(start_s, target_samples));
            }
        };

        let resampled = resample_to_rate(&native, INTERNAL_SAMPLE_RATE)?;
        let trim_start = (preroll_sec * f64::from(INTERNAL_SAMPLE_RATE)).round() as usize;
        Ok(resampled.slice(trim_start, target_samples))
    }

    fn decode_file_window_native(
        path: &Path,
        seek_sec: Option<f64>,
        max_duration_sec: Option<f64>,
    ) -> Result<AudioBuffer, AudioError> {
        let file = File::open(path)?;
        let mss = MediaSourceStream::new(Box::new(file), Default::default());

        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }

        let probe = symphonia::default::get_probe();
        let mut reader = probe
            .probe(
                &hint,
                mss,
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .map_err(|e| {
                AudioError::Decode(format!(
                    "symphonia probe failed for {}: {e}",
                    path.display()
                ))
            })?;

        let track = reader
            .tracks()
            .iter()
            .find(|t| t.codec_params.as_ref().and_then(|p| p.audio()).is_some())
            .ok_or_else(|| {
                AudioError::Decode(format!("no supported audio track in {}", path.display()))
            })?;

        let track_id = track.id;
        let audio_params = track
            .codec_params
            .as_ref()
            .and_then(|p| p.audio())
            .ok_or_else(|| AudioError::Decode("missing audio codec parameters".into()))?
            .clone();

        let codecs = Self::build_codec_registry();
        let mut decoder = codecs
            .make_audio_decoder(&audio_params, &AudioDecoderOptions::default())
            .map_err(|e| AudioError::Decode(format!("failed to create audio decoder: {e}")))?;

        let mut sample_rate = audio_params.sample_rate.unwrap_or(INTERNAL_SAMPLE_RATE);
        let mut num_channels = audio_params
            .channels
            .as_ref()
            .map(|c| c.count())
            .unwrap_or(2)
            .max(1);

        if let Some(target_sec) = seek_sec {
            if target_sec > 0.0 {
                if let Some(time) = Time::try_from_secs_f64(target_sec) {
                    let _ = reader.seek(
                        SeekMode::Accurate,
                        SeekTo::Time {
                            time,
                            track_id: Some(track_id),
                        },
                    );
                    decoder.reset();
                }
            }
        }

        let max_samples = max_duration_sec
            .map(|d| (d * f64::from(sample_rate)).ceil() as usize)
            .unwrap_or(usize::MAX);

        let mut planes: Vec<Vec<f32>> = vec![Vec::new(); num_channels];
        let mut interleaved: Vec<f32> = Vec::new();

        loop {
            let packet = match reader.next_packet() {
                Ok(Some(p)) => p,
                Ok(None) => break,
                Err(SymphoniaError::IoError(err))
                    if err.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    break;
                }
                Err(SymphoniaError::ResetRequired) => {
                    decoder.reset();
                    continue;
                }
                Err(e) => return Err(AudioError::Decode(format!("demux packet error: {e}"))),
            };

            if packet.track_id != track_id {
                continue;
            }

            let decoded = match decoder.decode(&packet) {
                Ok(buf) => buf,
                Err(SymphoniaError::DecodeError(_)) => continue,
                Err(SymphoniaError::IoError(err))
                    if err.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    break;
                }
                Err(e) => return Err(AudioError::Decode(format!("decode frame error: {e}"))),
            };

            let spec = decoded.spec();
            let frames = decoded.frames();
            if frames == 0 {
                continue;
            }
            sample_rate = spec.rate();
            let ch_count = spec.channels().count().max(1);
            if ch_count != num_channels {
                num_channels = ch_count;
                planes.resize_with(num_channels, Vec::new);
            }

            interleaved.clear();
            decoded.copy_to_vec_interleaved(&mut interleaved);
            for frame_idx in 0..frames {
                let base = frame_idx * num_channels;
                if base + num_channels > interleaved.len() {
                    break;
                }
                for (c, plane) in planes.iter_mut().enumerate() {
                    plane.push(interleaved[base + c]);
                }
            }

            if planes[0].len() >= max_samples {
                for plane in &mut planes {
                    plane.truncate(max_samples);
                }
                break;
            }
        }

        Ok(normalize_channel_planes(sample_rate, planes))
    }
}

/// High-quality FFT sample-rate conversion (`rubato::FftFixedIn`) to `target_rate`.
pub fn resample_to_rate(buf: &AudioBuffer, target_rate: u32) -> Result<AudioBuffer, AudioError> {
    if buf.sample_rate == target_rate || buf.num_samples() == 0 {
        return Ok(AudioBuffer {
            sample_rate: target_rate,
            layout: buf.layout,
            channels: buf.channels.clone(),
        });
    }

    let ch_count = buf.num_channels();
    let in_len = buf.num_samples();
    let chunk_size = 1024usize;
    let mut resampler = FftFixedIn::<f32>::new(
        buf.sample_rate as usize,
        target_rate as usize,
        chunk_size,
        2,
        ch_count,
    )
    .map_err(|e| AudioError::Resample(e.to_string()))?;

    let expected_out =
        ((in_len as f64) * f64::from(target_rate) / f64::from(buf.sample_rate)).round() as usize;
    let delay = resampler.output_delay();
    let mut out_planes = vec![Vec::with_capacity(expected_out + delay + chunk_size); ch_count];
    let mut in_chunk = vec![vec![0.0f32; chunk_size]; ch_count];

    let mut pos = 0usize;
    while pos < in_len {
        let avail = (in_len - pos).min(chunk_size);
        for (c, plane) in in_chunk.iter_mut().enumerate() {
            plane[..avail].copy_from_slice(&buf.channels[c][pos..pos + avail]);
            if avail < chunk_size {
                plane[avail..].fill(0.0);
            }
        }
        let resampled = resampler
            .process(&in_chunk, None)
            .map_err(|e| AudioError::Resample(e.to_string()))?;
        for (c, out_ch) in out_planes.iter_mut().enumerate() {
            out_ch.extend_from_slice(&resampled[c]);
        }
        pos += chunk_size;
    }

    // Flush filter delay tail with zero-padded frames
    let zero_chunk = vec![vec![0.0f32; chunk_size]; ch_count];
    while out_planes[0].len() < expected_out + delay {
        let resampled = resampler
            .process(&zero_chunk, None)
            .map_err(|e| AudioError::Resample(e.to_string()))?;
        for (c, out_ch) in out_planes.iter_mut().enumerate() {
            out_ch.extend_from_slice(&resampled[c]);
        }
    }

    // Strip rubato FFT filter startup delay and trim to exact expected output length.
    for ch in &mut out_planes {
        let start = delay.min(ch.len());
        let end = (start + expected_out).min(ch.len());
        let trimmed = ch[start..end].to_vec();
        *ch = trimmed;
    }

    Ok(AudioBuffer {
        sample_rate: target_rate,
        layout: buf.layout,
        channels: out_planes,
    })
}

/// Bounded byte-capped LRU cache for decoded 48 kHz audio buffers.
pub struct BoundedAudioCache {
    max_bytes: usize,
    used_bytes: usize,
    clock: u64,
    hits: u64,
    misses: u64,
    evictions: u64,
    entries: HashMap<PathBuf, (u64, usize, AudioBuffer)>,
}

impl BoundedAudioCache {
    #[must_use]
    pub fn new(max_bytes: usize) -> Self {
        Self {
            max_bytes: max_bytes.max(1024),
            used_bytes: 0,
            clock: 0,
            hits: 0,
            misses: 0,
            evictions: 0,
            entries: HashMap::new(),
        }
    }

    fn buffer_bytes(buf: &AudioBuffer) -> usize {
        buf.channels
            .iter()
            .map(|c| c.len() * std::mem::size_of::<f32>())
            .sum()
    }

    pub fn get_or_decode(&mut self, path: &Path) -> Result<AudioBuffer, AudioError> {
        if let Some((last_used, _, buf)) = self.entries.get_mut(path) {
            self.clock = self.clock.saturating_add(1);
            *last_used = self.clock;
            self.hits = self.hits.saturating_add(1);
            return Ok(buf.clone());
        }
        self.misses = self.misses.saturating_add(1);
        let decoded = AudioDecoder::decode_file_to_48k(path)?;
        self.insert(path.to_path_buf(), decoded.clone());
        Ok(decoded)
    }

    pub fn insert(&mut self, path: PathBuf, buf: AudioBuffer) {
        let bytes = Self::buffer_bytes(&buf);
        if let Some((_, old_bytes, _)) = self.entries.remove(&path) {
            self.used_bytes = self.used_bytes.saturating_sub(old_bytes);
        }
        while !self.entries.is_empty() && self.used_bytes.saturating_add(bytes) > self.max_bytes {
            let Some(oldest_key) = self
                .entries
                .iter()
                .min_by_key(|(_, (ts, _, _))| *ts)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            if let Some((_, evicted_bytes, _)) = self.entries.remove(&oldest_key) {
                self.used_bytes = self.used_bytes.saturating_sub(evicted_bytes);
                self.evictions = self.evictions.saturating_add(1);
            }
        }
        self.clock = self.clock.saturating_add(1);
        self.used_bytes = self.used_bytes.saturating_add(bytes);
        self.entries.insert(path, (self.clock, bytes, buf));
    }

    #[must_use]
    pub fn stats(&self) -> AudioCacheStats {
        AudioCacheStats {
            max_bytes: self.max_bytes,
            used_bytes: self.used_bytes,
            cached_entries: self.entries.len(),
            hits: self.hits,
            misses: self.misses,
            evictions: self.evictions,
        }
    }
}
