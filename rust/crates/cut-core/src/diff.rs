use crate::model::Timeline;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct TimelineDiff {
    pub changed: bool,
    pub added_clips: Vec<String>,
    pub removed_clips: Vec<String>,
    pub modified_clips: Vec<String>,
    pub added_tracks: Vec<String>,
    pub removed_tracks: Vec<String>,
    pub modified_tracks: Vec<String>,
    pub reordered_tracks: bool,
    pub added_markers: Vec<String>,
    pub removed_markers: Vec<String>,
    pub modified_markers: Vec<String>,
    pub added_assets: Vec<String>,
    pub added_subclips: Vec<String>,
    pub added_nested_sequences: Vec<String>,
    pub added_compound_clips: Vec<String>,
    pub clipboard_changed: bool,
}

pub fn compute_diff(before: &Timeline, after: &Timeline) -> TimelineDiff {
    let before_clips: BTreeMap<&str, _> = before.clips.iter().map(|c| (c.id.as_str(), c)).collect();
    let after_clips: BTreeMap<&str, _> = after.clips.iter().map(|c| (c.id.as_str(), c)).collect();

    let mut added_clips = Vec::new();
    let mut removed_clips = Vec::new();
    let mut modified_clips = Vec::new();

    for (id, clip) in &after_clips {
        match before_clips.get(id) {
            None => added_clips.push((*id).to_string()),
            Some(old) if *old != *clip => modified_clips.push((*id).to_string()),
            Some(_) => {}
        }
    }
    for id in before_clips.keys() {
        if !after_clips.contains_key(id) {
            removed_clips.push((*id).to_string());
        }
    }

    let before_tracks: BTreeMap<&str, _> =
        before.tracks.iter().map(|t| (t.id.as_str(), t)).collect();
    let after_tracks: BTreeMap<&str, _> = after.tracks.iter().map(|t| (t.id.as_str(), t)).collect();

    let mut added_tracks = Vec::new();
    let mut removed_tracks = Vec::new();
    let mut modified_tracks = Vec::new();

    for (id, track) in &after_tracks {
        match before_tracks.get(id) {
            None => added_tracks.push((*id).to_string()),
            Some(old) if *old != *track => modified_tracks.push((*id).to_string()),
            Some(_) => {}
        }
    }
    for id in before_tracks.keys() {
        if !after_tracks.contains_key(id) {
            removed_tracks.push((*id).to_string());
        }
    }

    let before_order: Vec<&str> = before.tracks.iter().map(|t| t.id.as_str()).collect();
    let after_order: Vec<&str> = after.tracks.iter().map(|t| t.id.as_str()).collect();
    let reordered_tracks =
        added_tracks.is_empty() && removed_tracks.is_empty() && before_order != after_order;

    let before_markers: BTreeMap<&str, _> =
        before.markers.iter().map(|m| (m.id.as_str(), m)).collect();
    let after_markers: BTreeMap<&str, _> =
        after.markers.iter().map(|m| (m.id.as_str(), m)).collect();

    let mut added_markers = Vec::new();
    let mut removed_markers = Vec::new();
    let mut modified_markers = Vec::new();

    for (id, marker) in &after_markers {
        match before_markers.get(id) {
            None => added_markers.push((*id).to_string()),
            Some(old) if *old != *marker => modified_markers.push((*id).to_string()),
            Some(_) => {}
        }
    }
    for id in before_markers.keys() {
        if !after_markers.contains_key(id) {
            removed_markers.push((*id).to_string());
        }
    }

    let added_assets: Vec<String> = after
        .assets
        .iter()
        .filter(|a| !before.assets.iter().any(|b| b.id == a.id))
        .map(|a| a.id.clone())
        .collect();
    let added_subclips: Vec<String> = after
        .subclips
        .iter()
        .filter(|s| !before.subclips.iter().any(|b| b.id == s.id))
        .map(|s| s.id.clone())
        .collect();
    let added_nested_sequences: Vec<String> = after
        .nested_sequences
        .iter()
        .filter(|s| !before.nested_sequences.iter().any(|b| b.id == s.id))
        .map(|s| s.id.clone())
        .collect();
    let added_compound_clips: Vec<String> = after
        .compound_clips
        .iter()
        .filter(|c| !before.compound_clips.iter().any(|b| b.id == c.id))
        .map(|c| c.id.clone())
        .collect();

    let clipboard_changed = before.clipboard != after.clipboard;

    let changed = before != after;

    TimelineDiff {
        changed,
        added_clips,
        removed_clips,
        modified_clips,
        added_tracks,
        removed_tracks,
        modified_tracks,
        reordered_tracks,
        added_markers,
        removed_markers,
        modified_markers,
        added_assets,
        added_subclips,
        added_nested_sequences,
        added_compound_clips,
        clipboard_changed,
    }
}
