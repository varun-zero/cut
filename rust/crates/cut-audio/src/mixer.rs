//! Deterministic multitrack audio mixer graph:
//! - Per-clip gain/pan + keyframed volume/pan + speed/pitch-preserve + clip DSP chain
//! - Constant-power and constant-gain audio crossfades honoring alignment & duration
//! - Track mute/solo, track gain/pan, track DSP chain
//! - Sidechain ducking (trigger track ducks target track)
//! - Recursive buses/submixes with cycle protection, stereo and 5.1 channel mapping
//! - Master DSP chain
//! - Frame/timecode audio scrubbing

use crate::dsp::{apply_dsp_chain, apply_sidechain_ducking};
use crate::stretch::{pitch_shift_semitones, time_stretch_wsola, varispeed};
use crate::{db_to_linear, AudioBuffer, AudioError, INTERNAL_SAMPLE_RATE};
use cut_core::{
    evaluate_keyframes, AudioChannelLayout, AudioCrossfade, AudioCrossfadeCurve, Clip, Timeline,
    Track, TrackKind, TransitionAlignment,
};
use std::collections::{BTreeMap, BTreeSet};

/// Pluggable audio source for loading clip audio into the mixer graph.
pub trait AudioSource {
    /// Load decoded 48 kHz planar audio for a clip's `asset_id` (and resolved file path if registered).
    fn load_asset_audio(
        &mut self,
        asset_id: &str,
        asset_path: Option<&str>,
    ) -> Result<AudioBuffer, AudioError>;
}

/// In-memory deterministic audio source for synthetic signal tests and headless pipelines.
#[derive(Default)]
pub struct MemoryAudioSource {
    assets: BTreeMap<String, AudioBuffer>,
}

impl MemoryAudioSource {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, asset_id: impl Into<String>, buf: AudioBuffer) {
        self.assets.insert(asset_id.into(), buf);
    }
}

impl AudioSource for MemoryAudioSource {
    fn load_asset_audio(
        &mut self,
        asset_id: &str,
        _asset_path: Option<&str>,
    ) -> Result<AudioBuffer, AudioError> {
        self.assets.get(asset_id).cloned().ok_or_else(|| {
            AudioError::Decode(format!("memory audio source missing asset '{asset_id}'"))
        })
    }
}

/// File-backed audio source using `AudioDecoder` + `BoundedAudioCache` (resampling to 48 kHz).
pub struct FileAudioSource {
    cache: crate::decode::BoundedAudioCache,
}

impl FileAudioSource {
    #[must_use]
    pub fn new(max_bytes: usize) -> Self {
        Self {
            cache: crate::decode::BoundedAudioCache::new(max_bytes),
        }
    }

    #[must_use]
    pub fn cache(&self) -> &crate::decode::BoundedAudioCache {
        &self.cache
    }
}

impl Default for FileAudioSource {
    fn default() -> Self {
        Self::new(128 * 1024 * 1024)
    }
}

impl AudioSource for FileAudioSource {
    fn load_asset_audio(
        &mut self,
        asset_id: &str,
        asset_path: Option<&str>,
    ) -> Result<AudioBuffer, AudioError> {
        let path_str = asset_path.ok_or_else(|| {
            AudioError::Decode(format!("asset '{asset_id}' has no registered file path"))
        })?;
        self.cache.get_or_decode(std::path::Path::new(path_str))
    }
}

/// Compute equal-power stereo pan gains `(left, right)` for `pan in [-1.0, 1.0]`.
#[must_use]
pub fn equal_power_pan(pan: f64) -> (f32, f32) {
    let p = pan.clamp(-1.0, 1.0);
    let angle = (p + 1.0) * 0.25 * std::f64::consts::PI; // [0, pi/2]
                                                         // Multiply by sqrt(2) so center pan (p = 0) yields unity (1.0, 1.0).
    let scale = std::f64::consts::SQRT_2;
    ((angle.cos() * scale) as f32, (angle.sin() * scale) as f32)
}

/// Evaluate crossfade gain `[0.0, 1.0]` for normalized progress `u in [0.0, 1.0]`.
#[must_use]
pub fn crossfade_gain(u: f64, curve: AudioCrossfadeCurve, fade_in: bool) -> f32 {
    let t = u.clamp(0.0, 1.0);
    let x = if fade_in { t } else { 1.0 - t };
    match curve {
        AudioCrossfadeCurve::ConstantGain => x as f32,
        AudioCrossfadeCurve::ConstantPower => (x * std::f64::consts::FRAC_PI_2).sin() as f32,
    }
}

fn evaluate_clip_param(clip: &Clip, keys: &[&str], local_frame: f64, default: f64) -> f64 {
    for &key in keys {
        if let Some(kfs) = clip.keyframes.get(key) {
            if let Some(val) = evaluate_keyframes(&kfs.keyframes, local_frame) {
                return val;
            }
        }
    }
    default
}

/// Render a single clip into a 48 kHz planar buffer aligned to its timeline duration.
fn render_clip_audio(
    clip: &Clip,
    source_buf: &AudioBuffer,
    fps: u32,
    target_layout: AudioChannelLayout,
) -> AudioBuffer {
    let sr = f64::from(INTERNAL_SAMPLE_RATE);
    let fps_f = f64::from(fps.max(1));
    let clip_samples = ((clip.duration_frames as f64) * sr / fps_f)
        .round()
        .max(1.0) as usize;
    let src_start = ((clip.source_in_frame as f64) * sr / fps_f).round() as usize;

    // Determine effective playback speed (combining clip.audio.speed and time_remap if enabled).
    let effective_speed = if let Some(ref remap) = clip.time_remap {
        if remap.enabled && remap.keyframes.len() >= 2 {
            let first = &remap.keyframes[0];
            let last = &remap.keyframes[remap.keyframes.len() - 1];
            let dt = (last.frame.saturating_sub(first.frame)).max(1) as f64;
            let ds = (last.value - first.value).abs().max(0.1);
            (ds / dt).clamp(0.1, 8.0) * clip.audio.speed
        } else {
            clip.audio.speed
        }
    } else {
        clip.audio.speed
    }
    .clamp(0.1, 8.0);

    let needed_src_samples = ((clip_samples as f64) * effective_speed).round().max(1.0) as usize;
    let mut chunk = source_buf.slice(src_start, needed_src_samples);

    if clip.reversed {
        for ch in &mut chunk.channels {
            ch.reverse();
        }
    }

    // Apply speed / time-stretch
    if (effective_speed - 1.0).abs() > 1e-4 {
        chunk = if clip.audio.pitch_preserve {
            time_stretch_wsola(&chunk, effective_speed)
        } else {
            varispeed(&chunk, effective_speed)
        };
    }

    // Apply pitch shift if configured
    if clip.audio.pitch_semitones.abs() > 1e-4 {
        chunk = pitch_shift_semitones(&chunk, clip.audio.pitch_semitones);
    }

    // Ensure exact timeline sample duration & target channel layout
    for ch in &mut chunk.channels {
        ch.resize(clip_samples, 0.0);
    }
    let mut out = chunk.to_layout(target_layout);

    // Apply clip-level DSP chain
    apply_dsp_chain(&mut out, &clip.audio.dsp_chain);

    // Apply per-sample keyframed gain/pan and crossfades
    let has_gain_kf =
        clip.keyframes.contains_key("volume_db") || clip.keyframes.contains_key("audio.gain_db");
    let has_pan_kf = clip.keyframes.contains_key("pan") || clip.keyframes.contains_key("audio.pan");
    let static_gain = db_to_linear(clip.audio.gain_db) as f32;
    let (static_l, static_r) = equal_power_pan(clip.audio.pan);

    let fade_in_window = crossfade_sample_window(
        clip.audio.crossfade_in.as_ref(),
        clip_samples,
        sr,
        fps_f,
        true,
    );
    let fade_out_window = crossfade_sample_window(
        clip.audio.crossfade_out.as_ref(),
        clip_samples,
        sr,
        fps_f,
        false,
    );

    for i in 0..clip_samples {
        let local_frame = (i as f64) * fps_f / sr;
        let g = if has_gain_kf {
            let db = evaluate_clip_param(
                clip,
                &["audio.gain_db", "volume_db"],
                local_frame,
                clip.audio.gain_db,
            );
            db_to_linear(db) as f32
        } else {
            static_gain
        };

        let (pan_l, pan_r) = if has_pan_kf {
            let p = evaluate_clip_param(clip, &["audio.pan", "pan"], local_frame, clip.audio.pan);
            equal_power_pan(p)
        } else {
            (static_l, static_r)
        };

        let mut env = 1.0f32;
        if let Some((start_s, end_s, curve)) = fade_in_window {
            if i < start_s {
                env *= 0.0;
            } else if i < end_s && end_s > start_s {
                let u = (i - start_s) as f64 / (end_s - start_s) as f64;
                env *= crossfade_gain(u, curve, true);
            }
        }
        if let Some((start_s, end_s, curve)) = fade_out_window {
            if i >= end_s {
                env *= 0.0;
            } else if i >= start_s && end_s > start_s {
                let u = (i - start_s) as f64 / (end_s - start_s) as f64;
                env *= crossfade_gain(u, curve, false);
            }
        }

        let gain_l = g * env * pan_l;
        let gain_r = g * env * pan_r;
        match out.layout {
            AudioChannelLayout::Stereo => {
                out.channels[0][i] *= gain_l;
                out.channels[1][i] *= gain_r;
            }
            AudioChannelLayout::Surround51 => {
                out.channels[0][i] *= gain_l;
                out.channels[1][i] *= gain_r;
                out.channels[2][i] *= g * env;
                out.channels[3][i] *= g * env;
                out.channels[4][i] *= gain_l;
                out.channels[5][i] *= gain_r;
            }
        }
    }

    out
}

fn crossfade_sample_window(
    cf: Option<&AudioCrossfade>,
    clip_samples: usize,
    sr: f64,
    fps: f64,
    is_in: bool,
) -> Option<(usize, usize, AudioCrossfadeCurve)> {
    let cf = cf?;
    if cf.duration_frames == 0 {
        return None;
    }
    let dur = (((cf.duration_frames as f64) * sr / fps).round() as usize)
        .max(1)
        .min(clip_samples);
    if is_in {
        let len = match cf.alignment {
            TransitionAlignment::Start => dur,
            TransitionAlignment::Center => (dur / 2).max(1),
            TransitionAlignment::End => dur,
        };
        Some((0, len.min(clip_samples), cf.curve))
    } else {
        let len = match cf.alignment {
            TransitionAlignment::Start => dur,
            TransitionAlignment::Center => (dur / 2).max(1),
            TransitionAlignment::End => dur,
        };
        let start = clip_samples.saturating_sub(len);
        Some((start, clip_samples, cf.curve))
    }
}

fn mix_into(dst: &mut AudioBuffer, src: &AudioBuffer, offset_samples: usize) {
    let converted = if src.layout == dst.layout {
        None
    } else {
        Some(src.to_layout(dst.layout))
    };
    let s_ref = converted.as_ref().unwrap_or(src);
    let dst_len = dst.num_samples();
    let src_len = s_ref.num_samples();
    if offset_samples >= dst_len || src_len == 0 {
        return;
    }
    let copy_n = src_len.min(dst_len - offset_samples);
    for (d_ch, s_ch) in dst.channels.iter_mut().zip(s_ref.channels.iter()) {
        for i in 0..copy_n {
            d_ch[offset_samples + i] += s_ch[i];
        }
    }
}

fn apply_gain_and_pan(buf: &mut AudioBuffer, gain_db: f64, pan: f64) {
    let g = db_to_linear(gain_db) as f32;
    let (pl, pr) = equal_power_pan(pan);
    let n = buf.num_samples();
    match buf.layout {
        AudioChannelLayout::Stereo => {
            for i in 0..n {
                buf.channels[0][i] *= g * pl;
                buf.channels[1][i] *= g * pr;
            }
        }
        AudioChannelLayout::Surround51 => {
            for i in 0..n {
                buf.channels[0][i] *= g * pl;
                buf.channels[1][i] *= g * pr;
                buf.channels[2][i] *= g;
                buf.channels[3][i] *= g;
                buf.channels[4][i] *= g * pl;
                buf.channels[5][i] *= g * pr;
            }
        }
    }
}

/// Mix the entire timeline deterministically to a 48 kHz planar `AudioBuffer`.
pub fn mix_timeline(
    timeline: &Timeline,
    source: &mut dyn AudioSource,
) -> Result<AudioBuffer, AudioError> {
    let total_frames = timeline
        .clips
        .iter()
        .map(Clip::end_frame)
        .max()
        .unwrap_or(0);
    let fps = timeline.fps.max(1);
    let total_samples =
        ((total_frames as f64) * f64::from(INTERNAL_SAMPLE_RATE) / f64::from(fps)).round() as usize;
    let master_layout = timeline.audio_channel_layout;
    if total_samples == 0 {
        return Ok(AudioBuffer::silent(INTERNAL_SAMPLE_RATE, master_layout, 0));
    }

    let asset_paths: BTreeMap<&str, &str> = timeline
        .assets
        .iter()
        .map(|a| (a.id.as_str(), a.path.as_str()))
        .collect();

    // Determine active solo state across audio tracks.
    let any_track_solo = timeline
        .tracks
        .iter()
        .any(|t| t.kind == TrackKind::Audio && t.solo);

    // 1. Render every track into its own planar buffer (including muted tracks if used as sidechain triggers).
    let mut track_buffers: BTreeMap<String, AudioBuffer> = BTreeMap::new();
    let mut track_map: BTreeMap<&str, &Track> = BTreeMap::new();

    for track in &timeline.tracks {
        track_map.insert(track.id.as_str(), track);
        let t_layout = track.audio.channel_layout;
        let mut t_buf = AudioBuffer::silent(INTERNAL_SAMPLE_RATE, t_layout, total_samples);

        // Sort clips deterministically by (start_frame, id).
        let mut clips: Vec<&Clip> = timeline
            .clips
            .iter()
            .filter(|c| c.track_id == track.id)
            .collect();
        clips.sort_by(|a, b| a.start_frame.cmp(&b.start_frame).then(a.id.cmp(&b.id)));

        for clip in clips {
            let path = asset_paths.get(clip.asset_id.as_str()).copied();
            // For video tracks, only mix if the audio source actually has an audio buffer for the clip.
            let loaded = match source.load_asset_audio(&clip.asset_id, path) {
                Ok(b) => b,
                Err(_) if track.kind != TrackKind::Audio => continue,
                Err(e) => return Err(e),
            };
            let rendered = render_clip_audio(clip, &loaded, fps, t_layout);
            let offset = ((clip.start_frame as f64) * f64::from(INTERNAL_SAMPLE_RATE)
                / f64::from(fps))
            .round() as usize;
            mix_into(&mut t_buf, &rendered, offset);
        }

        apply_dsp_chain(&mut t_buf, &track.audio.dsp_chain);
        apply_gain_and_pan(&mut t_buf, track.audio.gain_db, track.audio.pan);
        track_buffers.insert(track.id.clone(), t_buf);
    }

    // 2. Apply sidechain ducking deterministically in link order.
    // Snapshot trigger buffers first so chained sidechains are deterministic.
    let trigger_snapshots = track_buffers.clone();
    for link in &timeline.sidechain_links {
        if !link.enabled {
            continue;
        }
        if let (Some(trigger), Some(target)) = (
            trigger_snapshots.get(&link.trigger_track_id),
            track_buffers.get_mut(&link.target_track_id),
        ) {
            apply_sidechain_ducking(target, trigger, link);
        }
    }

    // 3. Route unmuted/solo-eligible tracks into buses or directly to master.
    let mut bus_accum: BTreeMap<String, AudioBuffer> = timeline
        .audio_buses
        .iter()
        .map(|b| {
            (
                b.id.clone(),
                AudioBuffer::silent(INTERNAL_SAMPLE_RATE, b.channel_layout, total_samples),
            )
        })
        .collect();
    let mut master = AudioBuffer::silent(INTERNAL_SAMPLE_RATE, master_layout, total_samples);

    for track in &timeline.tracks {
        if track.muted {
            continue;
        }
        if track.kind == TrackKind::Audio && any_track_solo && !track.solo {
            continue;
        }
        if let Some(t_buf) = track_buffers.get(&track.id) {
            if let Some(ref bid) = track.audio.bus_id {
                if let Some(b_buf) = bus_accum.get_mut(bid) {
                    mix_into(b_buf, t_buf, 0);
                    continue;
                }
            }
            mix_into(&mut master, t_buf, 0);
        }
    }

    // 4. Process recursive bus/submix tree in topological order (children before parents).
    let any_bus_solo = timeline.audio_buses.iter().any(|b| b.solo);
    let bus_order = topological_bus_order(timeline);
    let bus_defs: BTreeMap<&str, &cut_core::AudioBus> = timeline
        .audio_buses
        .iter()
        .map(|b| (b.id.as_str(), b))
        .collect();

    for bus_id in bus_order {
        let Some(bus_def) = bus_defs.get(bus_id.as_str()).copied() else {
            continue;
        };
        let Some(mut b_buf) = bus_accum.remove(&bus_id) else {
            continue;
        };
        if bus_def.muted || (any_bus_solo && !bus_def.solo) {
            continue;
        }
        apply_dsp_chain(&mut b_buf, &bus_def.dsp_chain);
        apply_gain_and_pan(&mut b_buf, bus_def.gain_db, bus_def.pan);

        if let Some(ref parent_id) = bus_def.output_bus_id {
            if let Some(parent_buf) = bus_accum.get_mut(parent_id) {
                mix_into(parent_buf, &b_buf, 0);
                continue;
            }
        }
        mix_into(&mut master, &b_buf, 0);
    }

    // 5. Master DSP chain.
    apply_dsp_chain(&mut master, &timeline.master_audio_dsp);
    Ok(master)
}

/// Topological sort of audio buses so child buses are mixed before their parent `output_bus_id`.
fn topological_bus_order(timeline: &Timeline) -> Vec<String> {
    let mut order = Vec::with_capacity(timeline.audio_buses.len());
    let mut remaining: BTreeSet<String> =
        timeline.audio_buses.iter().map(|b| b.id.clone()).collect();

    while !remaining.is_empty() {
        let mut progressed = false;
        let mut ready = Vec::new();
        for bus in &timeline.audio_buses {
            if !remaining.contains(&bus.id) {
                continue;
            }
            // Ready when no other remaining bus outputs into this bus.
            let has_unprocessed_child = timeline.audio_buses.iter().any(|other| {
                remaining.contains(&other.id) && other.output_bus_id.as_deref() == Some(&bus.id)
            });
            if !has_unprocessed_child {
                ready.push(bus.id.clone());
            }
        }
        for id in ready {
            remaining.remove(&id);
            order.push(id);
            progressed = true;
        }
        if !progressed {
            // Cycle guard: emit remaining deterministically.
            for id in remaining {
                order.push(id);
            }
            break;
        }
    }
    order
}

/// Extract a short audio scrubbing window (`window_ms`) centered at `frame`.
pub fn scrub_timeline(
    timeline: &Timeline,
    frame: u64,
    window_ms: f64,
    source: &mut dyn AudioSource,
) -> Result<AudioBuffer, AudioError> {
    let full = mix_timeline(timeline, source)?;
    let sr = f64::from(full.sample_rate.max(1));
    let fps = f64::from(timeline.fps.max(1));
    let win_samples = ((window_ms.clamp(5.0, 2000.0) * 0.001 * sr).round() as usize).max(1);
    let center = ((frame as f64) * sr / fps).round() as usize;
    let start = center.saturating_sub(win_samples / 2);
    Ok(full.slice(start, win_samples))
}
