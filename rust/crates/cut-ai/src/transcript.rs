use cut_audio::AudioBuffer;
use cut_core::{CaptionCue, Command, TranscriptWord};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Canonical English filler words tagged automatically during transcription.
pub const FILLER_WORDS: &[&str] = &[
    "um",
    "uh",
    "erm",
    "hmm",
    "like",
    "basically",
    "actually",
    "literally",
];

/// Returns true if a word token (ignoring outer punctuation and case) is a filler word.
#[must_use]
pub fn is_filler_word(word: &str) -> bool {
    let cleaned = word
        .trim()
        .trim_matches(|c: char| !c.is_ascii_alphanumeric())
        .to_ascii_lowercase();
    FILLER_WORDS.contains(&cleaned.as_str())
}

/// Configuration for deterministic local speech segmentation, diarization, and transcription.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TranscribeOptions {
    #[serde(default = "default_lang")]
    pub language: String,
    /// Speech activity RMS threshold in dBFS (default `-34.0`).
    #[serde(default = "default_speech_threshold_db")]
    pub speech_threshold_db: f64,
    /// Minimum active word duration in timeline frames (default `2`).
    #[serde(default = "default_min_word_frames")]
    pub min_word_frames: u64,
    /// Maximum number of diarized speaker clusters (1..=4).
    #[serde(default = "default_max_speakers")]
    pub max_speakers: usize,
    /// Optional reference vocabulary / script words aligned deterministically onto detected speech segments.
    #[serde(default)]
    pub hint_words: Option<Vec<String>>,
    /// Maximum words grouped per caption cue.
    #[serde(default = "default_words_per_cue")]
    pub max_words_per_cue: usize,
}

fn default_lang() -> String {
    "en".to_string()
}

fn default_speech_threshold_db() -> f64 {
    -34.0
}

fn default_min_word_frames() -> u64 {
    2
}

fn default_max_speakers() -> usize {
    2
}

fn default_words_per_cue() -> usize {
    6
}

impl Default for TranscribeOptions {
    fn default() -> Self {
        Self {
            language: default_lang(),
            speech_threshold_db: default_speech_threshold_db(),
            min_word_frames: default_min_word_frames(),
            max_speakers: default_max_speakers(),
            hint_words: None,
            max_words_per_cue: default_words_per_cue(),
        }
    }
}

/// Output of transcribing an audio clip buffer into word timestamps, speakers, and captions.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct TranscriptResult {
    pub language: String,
    pub words: Vec<TranscriptWord>,
    pub speaker_count: usize,
    pub filler_word_ids: Vec<String>,
    pub caption_cues: Vec<CaptionCue>,
}

/// Transcribes a planar `AudioBuffer` into word-level timestamps with speaker diarization
/// (zero-crossing pitch/timbre clustering) and automatic filler-word tagging.
#[must_use]
pub fn transcribe_audio_buffer(
    buf: &AudioBuffer,
    fps: u32,
    opts: &TranscribeOptions,
) -> TranscriptResult {
    let fps_u64 = u64::from(fps.max(1));
    let sr = f64::from(buf.sample_rate.max(1));
    let num_samples = buf.channels.first().map_or(0, Vec::len);
    if num_samples == 0 {
        return TranscriptResult {
            language: opts.language.clone(),
            words: Vec::new(),
            speaker_count: 0,
            filler_word_ids: Vec::new(),
            caption_cues: Vec::new(),
        };
    }

    // Downmix to mono deterministically.
    let ch_count = buf.channels.len().max(1) as f32;
    let mut mono = vec![0.0f32; num_samples];
    for ch in &buf.channels {
        for (dst, &s) in mono.iter_mut().zip(ch.iter()) {
            *dst += s / ch_count;
        }
    }

    let samples_per_frame = ((sr / fps_u64 as f64).round() as usize).max(1);
    let total_frames = num_samples.div_ceil(samples_per_frame);
    let threshold_lin = 10.0f64.powf(opts.speech_threshold_db / 20.0);

    // Compute per-frame RMS energy and zero-crossing rate.
    let mut active = vec![false; total_frames];
    let mut frame_zcr = vec![0.0f64; total_frames];
    let mut frame_rms = vec![0.0f64; total_frames];

    for f in 0..total_frames {
        let start = f * samples_per_frame;
        let end = (start + samples_per_frame).min(num_samples);
        let slice = &mono[start..end];
        if slice.is_empty() {
            continue;
        }
        let mut sum_sq = 0.0f64;
        let mut crossings = 0usize;
        for (i, &sample) in slice.iter().enumerate() {
            let v = f64::from(sample);
            sum_sq += v * v;
            if i > 0 && ((slice[i - 1] >= 0.0) != (sample >= 0.0)) {
                crossings += 1;
            }
        }
        let rms = (sum_sq / slice.len() as f64).sqrt();
        frame_rms[f] = rms;
        frame_zcr[f] = crossings as f64 / slice.len() as f64;
        active[f] = rms >= threshold_lin;
    }

    // Extract contiguous active speech segments (start_frame, end_frame, mean_zcr, peak_rms).
    let mut segments: Vec<(u64, u64, f64, f64)> = Vec::new();
    let min_len = opts.min_word_frames.max(1);
    let mut i = 0usize;
    while i < total_frames {
        if !active[i] {
            i += 1;
            continue;
        }
        let start = i;
        let mut zcr_sum = 0.0;
        let mut peak = 0.0f64;
        while i < total_frames && active[i] {
            zcr_sum += frame_zcr[i];
            peak = peak.max(frame_rms[i]);
            i += 1;
        }
        let dur = (i - start) as u64;
        if dur >= min_len {
            let mean_zcr = zcr_sum / dur as f64;
            segments.push((start as u64, i as u64, mean_zcr, peak));
        }
    }

    if segments.is_empty() {
        return TranscriptResult {
            language: opts.language.clone(),
            words: Vec::new(),
            speaker_count: 0,
            filler_word_ids: Vec::new(),
            caption_cues: Vec::new(),
        };
    }

    // Deterministic speaker diarization by clustering segment mean zero-crossing rate.
    let max_spk = opts.max_speakers.clamp(1, 4);
    let mut zcrs: Vec<f64> = segments.iter().map(|s| s.2).collect();
    zcrs.sort_by(|a, b| a.total_cmp(b));
    let min_z = zcrs.first().copied().unwrap_or(0.0);
    let max_z = zcrs.last().copied().unwrap_or(0.0);
    let z_span = max_z - min_z;
    let use_multi = max_spk > 1 && z_span > 0.02;

    let mut used_speakers = std::collections::BTreeSet::new();
    let mut words = Vec::with_capacity(segments.len());

    // If hint_words has more words than segments, subdivide long segments evenly.
    let expanded_segments: Vec<(u64, u64, f64, f64)> = if let Some(ref hints) = opts.hint_words {
        if hints.len() > segments.len() && !segments.is_empty() {
            let total_seg_dur: u64 = segments.iter().map(|s| s.1 - s.0).sum();
            let mut out = Vec::with_capacity(hints.len());
            let mut remaining_hints = hints.len();
            for (idx, &(s, e, z, p)) in segments.iter().enumerate() {
                let dur = e - s;
                let count = if idx + 1 == segments.len() {
                    remaining_hints.max(1)
                } else {
                    let frac = (dur as f64 / total_seg_dur.max(1) as f64) * hints.len() as f64;
                    (frac.round() as usize).clamp(1, remaining_hints.max(1))
                };
                remaining_hints = remaining_hints.saturating_sub(count);
                let step = (dur / count as u64).max(1);
                for k in 0..count {
                    let ws = s + (k as u64) * step;
                    let we = if k + 1 == count {
                        e.max(ws + 1)
                    } else {
                        (ws + step).min(e).max(ws + 1)
                    };
                    if ws < e {
                        out.push((ws, we, z, p));
                    }
                }
            }
            out
        } else {
            segments
        }
    } else {
        segments
    };

    for (idx, (start_frame, end_frame, zcr, peak_rms)) in expanded_segments.into_iter().enumerate()
    {
        let spk_idx = if use_multi {
            let norm = ((zcr - min_z) / z_span).clamp(0.0, 0.9999);
            (norm * max_spk as f64).floor() as usize + 1
        } else {
            1
        };
        let speaker = format!("Speaker {spk_idx}");
        used_speakers.insert(speaker.clone());

        let text = opts
            .hint_words
            .as_ref()
            .and_then(|h| h.get(idx))
            .cloned()
            .unwrap_or_else(|| format!("word_{}", idx + 1));
        let filler = is_filler_word(&text);
        let confidence = (0.72 + (peak_rms.min(1.0) * 0.27)).clamp(0.5, 0.99);
        words.push(TranscriptWord {
            id: format!("w_{}", idx + 1),
            text,
            start_frame,
            end_frame: end_frame.max(start_frame + 1),
            confidence,
            speaker: Some(speaker),
            is_filler: filler,
        });
    }

    let filler_word_ids = detect_filler_word_ids(&words);
    let caption_cues = transcript_to_caption_cues(&words, opts.max_words_per_cue.max(1));

    TranscriptResult {
        language: opts.language.clone(),
        words,
        speaker_count: used_speakers.len(),
        filler_word_ids,
        caption_cues,
    }
}

/// Returns the IDs of all filler words in a word list (checks both `is_filler` and lexical token).
#[must_use]
pub fn detect_filler_word_ids(words: &[TranscriptWord]) -> Vec<String> {
    words
        .iter()
        .filter(|w| w.is_filler || is_filler_word(&w.text))
        .map(|w| w.id.clone())
        .collect()
}

/// Groups word-level timestamps into readable timeline `CaptionCue`s respecting speaker changes.
#[must_use]
pub fn transcript_to_caption_cues(
    words: &[TranscriptWord],
    max_words_per_cue: usize,
) -> Vec<CaptionCue> {
    if words.is_empty() {
        return Vec::new();
    }
    let limit = max_words_per_cue.max(1);
    let mut cues = Vec::new();
    let mut chunk: Vec<&TranscriptWord> = Vec::new();

    for word in words {
        let speaker_changed = chunk
            .first()
            .is_some_and(|first| first.speaker != word.speaker);
        if !chunk.is_empty() && (chunk.len() >= limit || speaker_changed) {
            cues.push(build_cue_from_chunk(cues.len() + 1, &chunk));
            chunk.clear();
        }
        chunk.push(word);
    }
    if !chunk.is_empty() {
        cues.push(build_cue_from_chunk(cues.len() + 1, &chunk));
    }
    cues
}

fn build_cue_from_chunk(index: usize, chunk: &[&TranscriptWord]) -> CaptionCue {
    let start_frame = chunk.first().map_or(0, |w| w.start_frame);
    let end_frame = chunk
        .last()
        .map_or(start_frame + 1, |w| w.end_frame.max(start_frame + 1));
    let text = chunk
        .iter()
        .map(|w| w.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let speaker = chunk.first().and_then(|w| w.speaker.clone());
    CaptionCue {
        id: format!("cap_{index}"),
        start_frame,
        end_frame,
        text,
        speaker,
    }
}

/// Builds a `cut_core::Command::DeleteTranscriptWords` command targeting all detected filler words.
#[must_use]
pub fn build_delete_filler_words_command(
    clip_id: &str,
    words: &[TranscriptWord],
    ripple: bool,
) -> Option<Command> {
    let word_ids = detect_filler_word_ids(words);
    if word_ids.is_empty() {
        return None;
    }
    Some(Command::DeleteTranscriptWords {
        clip_id: clip_id.to_string(),
        word_ids,
        ripple,
    })
}
