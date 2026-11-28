//! Interchange timeline import and export: OpenTimelineIO (`.otio`), Final Cut Pro XML
//! (`.fcpxml` v1.10), and CMX3600 Edit Decision Lists (`.edl`).

use crate::MediaError;
use cut_core::{Clip, ClipColorLabel, Command, CommandBus, Timeline, TrackKind, TransitionKind};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Supported NLE timeline interchange formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InterchangeFormat {
    Otio,
    Fcpxml,
    Edl,
}

impl InterchangeFormat {
    pub fn parse(raw: &str) -> Result<Self, MediaError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "otio" | "opentimelineio" => Ok(Self::Otio),
            "fcpxml" | "fcp" | "xml" => Ok(Self::Fcpxml),
            "edl" | "cmx3600" => Ok(Self::Edl),
            other => Err(MediaError::Interchange(format!(
                "Unsupported interchange format '{other}'. Valid formats: otio, fcpxml, edl."
            ))),
        }
    }
}

/// Converts a parsed `Timeline` into undoable `cut-core` commands targeting `existing_track_ids`.
#[must_use]
pub fn timeline_to_import_commands(
    imported: &Timeline,
    existing_track_ids: &[String],
) -> Vec<Command> {
    let mut cmds = Vec::new();
    for asset in &imported.assets {
        cmds.push(Command::RegisterAsset {
            id: asset.id.clone(),
            path: asset.path.clone(),
            duration_frames: asset.duration_frames,
            width: asset.width,
            height: asset.height,
            fps: asset.fps,
        });
    }
    for track in &imported.tracks {
        if !existing_track_ids.iter().any(|id| id == &track.id) {
            cmds.push(Command::AddTrack {
                id: Some(track.id.clone()),
                name: track.name.clone(),
                kind: track.kind,
            });
        }
    }
    let mut clips = imported.clips.clone();
    clips.sort_by_key(|c| (c.track_id.clone(), c.start_frame));
    for clip in &clips {
        if clip.duration_frames >= 2 && clip.source_in_frame > 0 {
            cmds.push(Command::OverwriteEdit {
                track_id: clip.track_id.clone(),
                asset_id: clip.asset_id.clone(),
                name: Some(clip.name.clone()),
                source_in_frame: Some(clip.source_in_frame),
                source_out_frame: Some(clip.source_in_frame + clip.duration_frames),
                target_in_frame: clip.start_frame,
                target_out_frame: Some(clip.start_frame + clip.duration_frames),
            });
        } else {
            cmds.push(Command::AddClip {
                track_id: clip.track_id.clone(),
                asset_id: clip.asset_id.clone(),
                name: Some(clip.name.clone()),
                start_frame: clip.start_frame,
                duration_frames: clip.duration_frames.max(1),
            });
        }
    }
    for marker in &imported.markers {
        cmds.push(Command::AddMarker {
            start_frame: marker.start_frame,
            duration_frames: marker.duration_frames,
            label: marker.label.clone(),
            color: marker.color,
            notes: marker.notes.clone(),
        });
    }
    cmds
}

// ---------------------------------------------------------------------------
// 1. OpenTimelineIO (.otio) JSON
// ---------------------------------------------------------------------------

/// Exports a `Timeline` to OpenTimelineIO (`Timeline.1` / `Stack.1` / `Track.1` / `Clip.2` / `Gap.1` / `Transition.1` / `Marker.2`).
pub fn export_otio(timeline: &Timeline) -> Result<String, MediaError> {
    let fps = f64::from(timeline.fps.max(1));
    let asset_map: BTreeMap<&str, &cut_core::Asset> =
        timeline.assets.iter().map(|a| (a.id.as_str(), a)).collect();

    let mut otio_tracks = Vec::new();
    for track in &timeline.tracks {
        let mut clips: Vec<&Clip> = timeline
            .clips
            .iter()
            .filter(|c| c.track_id == track.id)
            .collect();
        clips.sort_by_key(|c| c.start_frame);

        let mut children = Vec::new();
        let mut cursor: u64 = 0;

        for clip in clips {
            if clip.start_frame > cursor {
                let gap_len = clip.start_frame - cursor;
                children.push(json!({
                    "OTIO_SCHEMA": "Gap.1",
                    "name": "",
                    "source_range": {
                        "OTIO_SCHEMA": "TimeRange.1",
                        "start_time": { "OTIO_SCHEMA": "RationalTime.1", "value": 0.0, "rate": fps },
                        "duration": { "OTIO_SCHEMA": "RationalTime.1", "value": gap_len as f64, "rate": fps }
                    }
                }));
            }

            if clip.transition_in.kind != TransitionKind::None
                && clip.transition_in.duration_frames > 0
            {
                let half = (clip.transition_in.duration_frames / 2).max(1);
                children.push(json!({
                    "OTIO_SCHEMA": "Transition.1",
                    "name": format!("{:?}", clip.transition_in.kind),
                    "transition_type": otio_transition_type(clip.transition_in.kind),
                    "in_offset": { "OTIO_SCHEMA": "RationalTime.1", "value": half as f64, "rate": fps },
                    "out_offset": { "OTIO_SCHEMA": "RationalTime.1", "value": (clip.transition_in.duration_frames - half) as f64, "rate": fps },
                    "metadata": {
                        "cut_transition_kind": clip.transition_in.kind
                    }
                }));
            }

            let target_url = asset_map
                .get(clip.asset_id.as_str())
                .map(|a| a.path.clone())
                .unwrap_or_else(|| clip.asset_id.clone());
            let avail_dur = asset_map
                .get(clip.asset_id.as_str())
                .map(|a| a.duration_frames)
                .unwrap_or(clip.source_in_frame + clip.duration_frames);

            children.push(json!({
                "OTIO_SCHEMA": "Clip.2",
                "name": clip.name,
                "source_range": {
                    "OTIO_SCHEMA": "TimeRange.1",
                    "start_time": { "OTIO_SCHEMA": "RationalTime.1", "value": clip.source_in_frame as f64, "rate": fps },
                    "duration": { "OTIO_SCHEMA": "RationalTime.1", "value": clip.duration_frames as f64, "rate": fps }
                },
                "media_reference": {
                    "OTIO_SCHEMA": "ExternalReference.1",
                    "name": clip.asset_id,
                    "target_url": target_url,
                    "available_range": {
                        "OTIO_SCHEMA": "TimeRange.1",
                        "start_time": { "OTIO_SCHEMA": "RationalTime.1", "value": 0.0, "rate": fps },
                        "duration": { "OTIO_SCHEMA": "RationalTime.1", "value": avail_dur as f64, "rate": fps }
                    }
                },
                "metadata": {
                    "cut_asset_id": clip.asset_id
                }
            }));

            cursor = clip.end_frame();
        }

        let kind = match track.kind {
            TrackKind::Audio => "Audio",
            TrackKind::Video | TrackKind::Overlay | TrackKind::Comp => "Video",
        };
        otio_tracks.push(json!({
            "OTIO_SCHEMA": "Track.1",
            "name": track.name,
            "kind": kind,
            "children": children,
            "metadata": {
                "cut_track_id": track.id,
                "cut_track_kind": track.kind
            }
        }));
    }

    let markers: Vec<Value> = timeline
        .markers
        .iter()
        .map(|m| {
            json!({
                "OTIO_SCHEMA": "Marker.2",
                "name": m.label,
                "color": format!("{:?}", m.color).to_ascii_uppercase(),
                "marked_range": {
                    "OTIO_SCHEMA": "TimeRange.1",
                    "start_time": { "OTIO_SCHEMA": "RationalTime.1", "value": m.start_frame as f64, "rate": fps },
                    "duration": { "OTIO_SCHEMA": "RationalTime.1", "value": m.duration_frames as f64, "rate": fps }
                },
                "comment": m.notes
            })
        })
        .collect();

    let doc = json!({
        "OTIO_SCHEMA": "Timeline.1",
        "name": timeline.name,
        "global_start_time": { "OTIO_SCHEMA": "RationalTime.1", "value": 0.0, "rate": fps },
        "metadata": {
            "cut_width": timeline.width,
            "cut_height": timeline.height,
            "cut_fps": timeline.fps
        },
        "tracks": {
            "OTIO_SCHEMA": "Stack.1",
            "name": "tracks",
            "children": otio_tracks,
            "markers": markers
        }
    });

    serde_json::to_string_pretty(&doc)
        .map_err(|e| MediaError::Interchange(format!("OTIO serialize error: {e}")))
}

/// Imports an OpenTimelineIO (`.otio`) JSON string into a validated `Timeline`.
pub fn import_otio(otio_json: &str) -> Result<Timeline, MediaError> {
    let root: Value = serde_json::from_str(otio_json)
        .map_err(|e| MediaError::Interchange(format!("Invalid OTIO JSON: {e}")))?;
    let schema = root
        .get("OTIO_SCHEMA")
        .and_then(Value::as_str)
        .unwrap_or("");
    if !schema.starts_with("Timeline.") {
        return Err(MediaError::Interchange(format!(
            "Expected OTIO Timeline schema, got '{schema}'."
        )));
    }

    let name = root
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("imported_otio")
        .to_string();
    let fps = root
        .get("metadata")
        .and_then(|m| m.get("cut_fps"))
        .and_then(Value::as_u64)
        .or_else(|| {
            root.get("global_start_time")
                .and_then(|t| t.get("rate"))
                .and_then(Value::as_f64)
                .map(|r| r.round() as u64)
        })
        .unwrap_or(30)
        .max(1) as u32;
    let width = root
        .get("metadata")
        .and_then(|m| m.get("cut_width"))
        .and_then(Value::as_u64)
        .unwrap_or(1920) as u32;
    let height = root
        .get("metadata")
        .and_then(|m| m.get("cut_height"))
        .and_then(Value::as_u64)
        .unwrap_or(1080) as u32;

    let mut bus = CommandBus::new(Timeline::new(name, fps, width, height));
    let mut registered_assets: BTreeMap<String, ()> = BTreeMap::new();

    let stack = root
        .get("tracks")
        .ok_or_else(|| MediaError::Interchange("OTIO Timeline missing 'tracks' stack.".into()))?;
    let track_arr = stack
        .get("children")
        .and_then(Value::as_array)
        .ok_or_else(|| MediaError::Interchange("OTIO Stack missing 'children' array.".into()))?;

    let mut v_idx = 0usize;
    let mut a_idx = 0usize;

    for trk in track_arr {
        let kind_str = trk.get("kind").and_then(Value::as_str).unwrap_or("Video");
        let kind = if kind_str.eq_ignore_ascii_case("audio") {
            TrackKind::Audio
        } else {
            TrackKind::Video
        };
        let track_id = trk
            .get("metadata")
            .and_then(|m| m.get("cut_track_id"))
            .and_then(Value::as_str)
            .map(ToString::to_string)
            .unwrap_or_else(|| {
                if kind == TrackKind::Audio {
                    a_idx += 1;
                    format!("track_a{a_idx}")
                } else {
                    v_idx += 1;
                    format!("track_v{v_idx}")
                }
            });
        let track_name = trk
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or(&track_id)
            .to_string();

        if !bus.timeline.tracks.iter().any(|t| t.id == track_id) {
            bus.execute(
                &Command::AddTrack {
                    id: Some(track_id.clone()),
                    name: track_name,
                    kind,
                },
                false,
            )
            .map_err(|e| MediaError::Interchange(e.message))?;
        }

        let mut cursor: u64 = 0;
        let mut pending_transition: Option<(TransitionKind, u64)> = None;

        if let Some(children) = trk.get("children").and_then(Value::as_array) {
            for item in children {
                let item_schema = item
                    .get("OTIO_SCHEMA")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if item_schema.starts_with("Gap.") {
                    let dur = otio_range_frames(item.get("source_range"), fps).1;
                    cursor = cursor.saturating_add(dur);
                } else if item_schema.starts_with("Transition.") {
                    let in_off = otio_time_frames(item.get("in_offset"), fps);
                    let out_off = otio_time_frames(item.get("out_offset"), fps);
                    let total_dur = (in_off + out_off).max(1);
                    let t_kind = item
                        .get("metadata")
                        .and_then(|m| m.get("cut_transition_kind"))
                        .and_then(|v| serde_json::from_value::<TransitionKind>(v.clone()).ok())
                        .unwrap_or_else(|| {
                            let tt = item
                                .get("transition_type")
                                .and_then(Value::as_str)
                                .unwrap_or("");
                            if tt.contains("Dissolve") {
                                TransitionKind::Dissolve
                            } else {
                                TransitionKind::Fade
                            }
                        });
                    pending_transition = Some((t_kind, total_dur));
                } else if item_schema.starts_with("Clip.") {
                    let (src_in, dur) = otio_range_frames(item.get("source_range"), fps);
                    let dur = dur.max(1);
                    let clip_name = item
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("Clip")
                        .to_string();
                    let media_ref = item.get("media_reference");
                    let asset_id = item
                        .get("metadata")
                        .and_then(|m| m.get("cut_asset_id"))
                        .and_then(Value::as_str)
                        .or_else(|| {
                            media_ref
                                .and_then(|r| r.get("name"))
                                .and_then(Value::as_str)
                        })
                        .unwrap_or(&clip_name)
                        .to_string();
                    let target_url = media_ref
                        .and_then(|r| r.get("target_url"))
                        .and_then(Value::as_str)
                        .unwrap_or(&asset_id)
                        .to_string();
                    let avail_dur = media_ref
                        .and_then(|r| r.get("available_range"))
                        .map(|r| otio_range_frames(Some(r), fps).1)
                        .unwrap_or(src_in + dur)
                        .max(src_in + dur);

                    if !registered_assets.contains_key(&asset_id) {
                        let _ = bus.execute(
                            &Command::RegisterAsset {
                                id: asset_id.clone(),
                                path: target_url,
                                duration_frames: avail_dur,
                                width,
                                height,
                                fps,
                            },
                            false,
                        );
                        registered_assets.insert(asset_id.clone(), ());
                    }

                    add_imported_clip(
                        &mut bus,
                        &ImportedClipSpec {
                            track_id: &track_id,
                            asset_id: &asset_id,
                            name: &clip_name,
                            start_frame: cursor,
                            duration_frames: dur,
                            source_in_frame: src_in,
                            transition_in: pending_transition.take(),
                        },
                    )?;
                    cursor = cursor.saturating_add(dur);
                }
            }
        }
    }

    if let Some(markers) = stack.get("markers").and_then(Value::as_array) {
        for m in markers {
            let (start_frame, dur) = otio_range_frames(m.get("marked_range"), fps);
            let label = m
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("Marker")
                .to_string();
            let notes = m
                .get("comment")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let _ = bus.execute(
                &Command::AddMarker {
                    start_frame,
                    duration_frames: dur,
                    label,
                    color: ClipColorLabel::Orange,
                    notes,
                },
                false,
            );
        }
    }

    Ok(bus.timeline)
}

fn otio_time_frames(val: Option<&Value>, timeline_fps: u32) -> u64 {
    let Some(v) = val else { return 0 };
    let raw = v.get("value").and_then(Value::as_f64).unwrap_or(0.0);
    let rate = v
        .get("rate")
        .and_then(Value::as_f64)
        .unwrap_or(f64::from(timeline_fps.max(1)));
    if rate <= 0.0 {
        return raw.round().max(0.0) as u64;
    }
    (raw * f64::from(timeline_fps.max(1)) / rate)
        .round()
        .max(0.0) as u64
}

fn otio_range_frames(val: Option<&Value>, timeline_fps: u32) -> (u64, u64) {
    let Some(v) = val else { return (0, 0) };
    let start = otio_time_frames(v.get("start_time"), timeline_fps);
    let dur = otio_time_frames(v.get("duration"), timeline_fps);
    (start, dur)
}

fn otio_transition_type(kind: TransitionKind) -> &'static str {
    match kind {
        TransitionKind::Dissolve | TransitionKind::Fade => "SMPTE_Dissolve",
        _ => "Custom_Transition",
    }
}

// ---------------------------------------------------------------------------
// 2. Final Cut Pro XML (FCPXML v1.10)
// ---------------------------------------------------------------------------

/// Exports a `Timeline` to FCPXML v1.10 (`<fcpxml>`, `<resources>`, `<sequence>`, `<spine>`).
pub fn export_fcpxml(timeline: &Timeline) -> Result<String, MediaError> {
    let fps = timeline.fps.max(1);
    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    xml.push_str("<fcpxml version=\"1.10\">\n");
    xml.push_str("  <resources>\n");
    xml.push_str(&format!(
        "    <format id=\"r1\" name=\"FFVideoFormat{}p{}\" frameDuration=\"1/{fps}s\" width=\"{}\" height=\"{}\"/>\n",
        timeline.height, fps, timeline.width, timeline.height
    ));

    let mut asset_ref_ids: BTreeMap<String, String> = BTreeMap::new();
    let mut next_r = 2usize;
    for asset in &timeline.assets {
        let rid = format!("r{next_r}");
        next_r += 1;
        xml.push_str(&format!(
            "    <asset id=\"{rid}\" name=\"{}\" src=\"{}\" start=\"0/{fps}s\" duration=\"{}/{fps}s\" hasVideo=\"1\" hasAudio=\"1\"/>\n",
            xml_escape(&asset.id),
            xml_escape(&asset.path),
            asset.duration_frames
        ));
        asset_ref_ids.insert(asset.id.clone(), rid);
    }
    for clip in &timeline.clips {
        if !asset_ref_ids.contains_key(&clip.asset_id) {
            let rid = format!("r{next_r}");
            next_r += 1;
            let dur = clip.source_in_frame + clip.duration_frames;
            xml.push_str(&format!(
                "    <asset id=\"{rid}\" name=\"{}\" src=\"{}\" start=\"0/{fps}s\" duration=\"{dur}/{fps}s\" hasVideo=\"1\" hasAudio=\"1\"/>\n",
                xml_escape(&clip.asset_id),
                xml_escape(&clip.asset_id),
            ));
            asset_ref_ids.insert(clip.asset_id.clone(), rid);
        }
    }
    xml.push_str("  </resources>\n");
    xml.push_str("  <library>\n");
    xml.push_str(&format!(
        "    <event name=\"{}\">\n",
        xml_escape(&timeline.name)
    ));
    let total_dur = timeline
        .clips
        .iter()
        .map(Clip::end_frame)
        .max()
        .unwrap_or(0);
    xml.push_str(&format!(
        "      <project name=\"{}\">\n",
        xml_escape(&timeline.name)
    ));
    xml.push_str(&format!(
        "        <sequence format=\"r1\" duration=\"{total_dur}/{fps}s\" tcStart=\"0/{fps}s\">\n"
    ));
    xml.push_str("          <spine>\n");

    let primary_track = timeline
        .tracks
        .iter()
        .find(|t| t.kind == TrackKind::Video)
        .map(|t| t.id.as_str())
        .unwrap_or("track_v1");

    let mut primary_clips: Vec<&Clip> = timeline
        .clips
        .iter()
        .filter(|c| c.track_id == primary_track)
        .collect();
    primary_clips.sort_by_key(|c| c.start_frame);

    let mut cursor: u64 = 0;
    for clip in &primary_clips {
        if clip.start_frame > cursor {
            let gap = clip.start_frame - cursor;
            xml.push_str(&format!(
                "            <gap name=\"Gap\" offset=\"{cursor}/{fps}s\" duration=\"{gap}/{fps}s\"/>\n"
            ));
        }
        if clip.transition_in.kind != TransitionKind::None && clip.transition_in.duration_frames > 0
        {
            xml.push_str(&format!(
                "            <transition name=\"{:?}\" offset=\"{}/{fps}s\" duration=\"{}/{fps}s\"/>\n",
                clip.transition_in.kind, clip.start_frame, clip.transition_in.duration_frames
            ));
        }
        let rid = asset_ref_ids
            .get(&clip.asset_id)
            .map(String::as_str)
            .unwrap_or("r2");
        xml.push_str(&format!(
            "            <asset-clip ref=\"{rid}\" name=\"{}\" offset=\"{}/{fps}s\" start=\"{}/{fps}s\" duration=\"{}/{fps}s\" lane=\"0\"/>\n",
            xml_escape(&clip.name),
            clip.start_frame,
            clip.source_in_frame,
            clip.duration_frames
        ));
        cursor = clip.end_frame();
    }

    // Secondary video/audio lanes
    for (t_idx, track) in timeline.tracks.iter().enumerate() {
        if track.id == primary_track {
            continue;
        }
        let lane: i32 = if track.kind == TrackKind::Audio {
            -((t_idx as i32).max(1))
        } else {
            (t_idx as i32).max(1)
        };
        let mut tclips: Vec<&Clip> = timeline
            .clips
            .iter()
            .filter(|c| c.track_id == track.id)
            .collect();
        tclips.sort_by_key(|c| c.start_frame);
        for clip in tclips {
            let rid = asset_ref_ids
                .get(&clip.asset_id)
                .map(String::as_str)
                .unwrap_or("r2");
            xml.push_str(&format!(
                "            <asset-clip ref=\"{rid}\" name=\"{}\" offset=\"{}/{fps}s\" start=\"{}/{fps}s\" duration=\"{}/{fps}s\" lane=\"{lane}\"/>\n",
                xml_escape(&clip.name),
                clip.start_frame,
                clip.source_in_frame,
                clip.duration_frames
            ));
        }
    }

    for marker in &timeline.markers {
        xml.push_str(&format!(
            "            <marker start=\"{}/{fps}s\" duration=\"{}/{fps}s\" value=\"{}\" note=\"{}\"/>\n",
            marker.start_frame,
            marker.duration_frames.max(1),
            xml_escape(&marker.label),
            xml_escape(&marker.notes)
        ));
    }

    xml.push_str("          </spine>\n");
    xml.push_str("        </sequence>\n");
    xml.push_str("      </project>\n");
    xml.push_str("    </event>\n");
    xml.push_str("  </library>\n");
    xml.push_str("</fcpxml>\n");
    Ok(xml)
}

/// Imports an FCPXML v1.x document into a validated `Timeline`.
pub fn import_fcpxml(xml: &str) -> Result<Timeline, MediaError> {
    if !xml.contains("<fcpxml") {
        return Err(MediaError::Interchange(
            "Input does not contain a <fcpxml> root element.".into(),
        ));
    }
    let mut fps = 30u32;
    let mut width = 1920u32;
    let mut height = 1080u32;
    let mut project_name = "imported_fcpxml".to_string();
    let mut assets_by_ref: BTreeMap<String, (String, String, u64)> = BTreeMap::new();

    for tag in iter_xml_tags(xml) {
        if tag.name == "format" {
            if let Some(w) = tag.attr("width").and_then(|s| s.parse::<u32>().ok()) {
                width = w.max(2);
            }
            if let Some(h) = tag.attr("height").and_then(|s| s.parse::<u32>().ok()) {
                height = h.max(2);
            }
            if let Some(fd) = tag.attr("frameDuration") {
                if let Some(parsed_fps) = parse_fcpxml_frame_duration_to_fps(fd) {
                    fps = parsed_fps;
                }
            }
        } else if tag.name == "project" {
            if let Some(n) = tag.attr("name") {
                project_name = xml_unescape(n);
            }
        } else if tag.name == "asset" {
            if let Some(id) = tag.attr("id") {
                let name = tag
                    .attr("name")
                    .map(xml_unescape)
                    .unwrap_or_else(|| id.to_string());
                let src = tag
                    .attr("src")
                    .map(xml_unescape)
                    .unwrap_or_else(|| name.clone());
                let dur = tag
                    .attr("duration")
                    .map(|d| parse_fcpxml_time_frames(d, fps))
                    .unwrap_or(300);
                assets_by_ref.insert(id.to_string(), (name, src, dur.max(1)));
            }
        }
    }

    let mut bus = CommandBus::new(Timeline::new(project_name, fps, width, height));
    for (asset_name, src, dur) in assets_by_ref.values() {
        let _ = bus.execute(
            &Command::RegisterAsset {
                id: asset_name.clone(),
                path: src.clone(),
                duration_frames: *dur,
                width,
                height,
                fps,
            },
            false,
        );
    }

    let mut pending_transition: Option<(TransitionKind, u64)> = None;
    for tag in iter_xml_tags(xml) {
        if tag.name == "transition" {
            let dur = tag
                .attr("duration")
                .map(|d| parse_fcpxml_time_frames(d, fps))
                .unwrap_or(12)
                .max(1);
            let tname = tag.attr("name").unwrap_or("Dissolve").to_ascii_lowercase();
            let kind = if tname.contains("fade") {
                TransitionKind::Fade
            } else if tname.contains("wipe") {
                TransitionKind::Wipe
            } else {
                TransitionKind::Dissolve
            };
            pending_transition = Some((kind, dur));
        } else if tag.name == "asset-clip" {
            let ref_id = tag.attr("ref").unwrap_or("");
            let (asset_id, _, _) = assets_by_ref
                .get(ref_id)
                .cloned()
                .unwrap_or_else(|| (ref_id.to_string(), ref_id.to_string(), 300));
            let clip_name = tag
                .attr("name")
                .map(xml_unescape)
                .unwrap_or_else(|| asset_id.clone());
            let offset = tag
                .attr("offset")
                .map(|s| parse_fcpxml_time_frames(s, fps))
                .unwrap_or(0);
            let start = tag
                .attr("start")
                .map(|s| parse_fcpxml_time_frames(s, fps))
                .unwrap_or(0);
            let duration = tag
                .attr("duration")
                .map(|s| parse_fcpxml_time_frames(s, fps))
                .unwrap_or(30)
                .max(1);
            let lane: i32 = tag
                .attr("lane")
                .and_then(|s| s.parse::<i32>().ok())
                .unwrap_or(0);
            let (track_id, track_kind) = if lane < 0 {
                (format!("track_a{}", lane.unsigned_abs()), TrackKind::Audio)
            } else if lane == 0 {
                ("track_v1".to_string(), TrackKind::Video)
            } else {
                (format!("track_v{}", lane + 1), TrackKind::Video)
            };
            if !bus.timeline.tracks.iter().any(|t| t.id == track_id) {
                bus.execute(
                    &Command::AddTrack {
                        id: Some(track_id.clone()),
                        name: track_id.clone(),
                        kind: track_kind,
                    },
                    false,
                )
                .map_err(|e| MediaError::Interchange(e.message))?;
            }
            add_imported_clip(
                &mut bus,
                &ImportedClipSpec {
                    track_id: &track_id,
                    asset_id: &asset_id,
                    name: &clip_name,
                    start_frame: offset,
                    duration_frames: duration,
                    source_in_frame: start,
                    transition_in: pending_transition.take(),
                },
            )?;
        } else if tag.name == "marker" {
            let start = tag
                .attr("start")
                .map(|s| parse_fcpxml_time_frames(s, fps))
                .unwrap_or(0);
            let duration = tag
                .attr("duration")
                .map(|s| parse_fcpxml_time_frames(s, fps))
                .unwrap_or(1);
            let label = tag
                .attr("value")
                .map(xml_unescape)
                .unwrap_or_else(|| "Marker".into());
            let notes = tag.attr("note").map(xml_unescape).unwrap_or_default();
            let _ = bus.execute(
                &Command::AddMarker {
                    start_frame: start,
                    duration_frames: duration,
                    label,
                    color: ClipColorLabel::Orange,
                    notes,
                },
                false,
            );
        }
    }

    Ok(bus.timeline)
}

struct XmlTag {
    name: String,
    attrs: Vec<(String, String)>,
}

impl XmlTag {
    fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

fn iter_xml_tags(xml: &str) -> Vec<XmlTag> {
    let mut tags = Vec::new();
    let bytes = xml.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            let start = i + 1;
            let mut end = start;
            let mut in_quote = false;
            while end < bytes.len() {
                if bytes[end] == b'"' {
                    in_quote = !in_quote;
                } else if bytes[end] == b'>' && !in_quote {
                    break;
                }
                end += 1;
            }
            if end < bytes.len() {
                let inner = xml[start..end].trim();
                if !inner.starts_with('/') && !inner.starts_with('?') && !inner.starts_with('!') {
                    let inner = inner.trim_end_matches('/').trim();
                    if let Some(tag) = parse_single_xml_tag(inner) {
                        tags.push(tag);
                    }
                }
            }
            i = end + 1;
        } else {
            i += 1;
        }
    }
    tags
}

fn parse_single_xml_tag(inner: &str) -> Option<XmlTag> {
    let mut chars = inner.char_indices().peekable();
    let mut name_end = inner.len();
    for (idx, ch) in chars.by_ref() {
        if ch.is_whitespace() {
            name_end = idx;
            break;
        }
    }
    let name = inner[..name_end].trim().to_string();
    if name.is_empty() {
        return None;
    }
    let mut attrs = Vec::new();
    let rest = &inner[name_end..];
    let mut cursor = 0usize;
    while cursor < rest.len() {
        let slice = &rest[cursor..];
        let trimmed_off = slice.len() - slice.trim_start().len();
        cursor += trimmed_off;
        if cursor >= rest.len() {
            break;
        }
        let rem = &rest[cursor..];
        let Some(eq_pos) = rem.find('=') else {
            break;
        };
        let key = rem[..eq_pos].trim().to_string();
        let after_eq = &rem[eq_pos + 1..];
        let Some(q1) = after_eq.find('"') else {
            break;
        };
        let val_start = &after_eq[q1 + 1..];
        let Some(q2) = val_start.find('"') else {
            break;
        };
        let val = val_start[..q2].to_string();
        attrs.push((key, val));
        cursor += eq_pos + 1 + q1 + 1 + q2 + 1;
    }
    Some(XmlTag { name, attrs })
}

fn parse_fcpxml_frame_duration_to_fps(raw: &str) -> Option<u32> {
    let s = raw.trim().trim_end_matches('s');
    let (num, den) = s.split_once('/')?;
    let n = num.parse::<f64>().ok()?;
    let d = den.parse::<f64>().ok()?;
    if n > 0.0 && d > 0.0 {
        Some((d / n).round().max(1.0) as u32)
    } else {
        None
    }
}

fn parse_fcpxml_time_frames(raw: &str, fps: u32) -> u64 {
    let s = raw.trim().trim_end_matches('s');
    if let Some((num, den)) = s.split_once('/') {
        let n = num.parse::<f64>().unwrap_or(0.0);
        let d = den.parse::<f64>().unwrap_or(1.0);
        if d > 0.0 {
            return (n * f64::from(fps.max(1)) / d).round().max(0.0) as u64;
        }
    }
    (s.parse::<f64>().unwrap_or(0.0) * f64::from(fps.max(1)))
        .round()
        .max(0.0) as u64
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn xml_unescape(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&gt;", ">")
        .replace("&lt;", "<")
        .replace("&amp;", "&")
}

// ---------------------------------------------------------------------------
// 3. CMX3600 EDL
// ---------------------------------------------------------------------------

/// Exports a `Timeline` to a CMX3600 Edit Decision List (`.edl`) using SMPTE `HH:MM:SS:FF`.
pub fn export_edl(timeline: &Timeline) -> Result<String, MediaError> {
    let fps = timeline.fps.max(1);
    let mut out = String::new();
    out.push_str(&format!("TITLE: {}\n", timeline.name));
    out.push_str("FCM: NON-DROP FRAME\n\n");

    let mut clips: Vec<&Clip> = timeline.clips.iter().collect();
    clips.sort_by_key(|c| (c.start_frame, c.track_id.clone()));

    for (idx, clip) in clips.iter().enumerate() {
        let track_kind = timeline
            .tracks
            .iter()
            .find(|t| t.id == clip.track_id)
            .map(|t| t.kind)
            .unwrap_or(TrackKind::Video);
        let channel = if track_kind == TrackKind::Audio {
            "AA"
        } else {
            "V"
        };
        let reel = sanitize_edl_reel(&clip.asset_id);
        let (edit_type, trans_dur) = if clip.transition_in.kind != TransitionKind::None
            && clip.transition_in.duration_frames > 0
        {
            (
                "D",
                format!("{:03}", clip.transition_in.duration_frames.min(999)),
            )
        } else {
            ("C", "   ".to_string())
        };

        let src_in = frames_to_smpte(clip.source_in_frame, fps);
        let src_out = frames_to_smpte(clip.source_in_frame + clip.duration_frames, fps);
        let rec_in = frames_to_smpte(clip.start_frame, fps);
        let rec_out = frames_to_smpte(clip.end_frame(), fps);

        out.push_str(&format!(
            "{:03}  {:<8} {:<4} {:<2} {:<3} {} {} {} {}\n",
            idx + 1,
            reel,
            channel,
            edit_type,
            trans_dur,
            src_in,
            src_out,
            rec_in,
            rec_out
        ));
        out.push_str(&format!("* FROM CLIP NAME: {}\n", clip.name));
        out.push_str(&format!("* SOURCE FILE: {}\n\n", clip.asset_id));
    }

    Ok(out)
}

/// Imports a CMX3600 `.edl` string into a validated `Timeline`.
pub fn import_edl(edl: &str, fps: u32, width: u32, height: u32) -> Result<Timeline, MediaError> {
    let fps = fps.max(1);
    let mut title = "imported_edl".to_string();

    struct PendingEvent {
        reel: String,
        channel: String,
        is_dissolve: bool,
        trans_frames: u64,
        src_in: u64,
        rec_in: u64,
        rec_out: u64,
        clip_name: Option<String>,
        asset_id: Option<String>,
    }

    let mut events: Vec<PendingEvent> = Vec::new();
    for line in edl.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(t) = trimmed.strip_prefix("TITLE:") {
            title = t.trim().to_string();
            continue;
        }
        if trimmed.starts_with("FCM:") {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("* FROM CLIP NAME:") {
            if let Some(last) = events.last_mut() {
                last.clip_name = Some(rest.trim().to_string());
            }
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("* SOURCE FILE:") {
            if let Some(last) = events.last_mut() {
                last.asset_id = Some(rest.trim().to_string());
            }
            continue;
        }
        if trimmed.starts_with('*') {
            continue;
        }

        let tokens: Vec<&str> = trimmed.split_whitespace().collect();
        if tokens.len() < 8 || !tokens[0].bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let reel = tokens[1].to_string();
        let channel = tokens[2].to_string();
        let edit = tokens[3];
        let (is_dissolve, trans_frames, tc_offset) = if edit == "D" || edit == "W" {
            let td = tokens[4].parse::<u64>().unwrap_or(12);
            (true, td, 5usize)
        } else {
            (false, 0, 4usize)
        };
        if tokens.len() < tc_offset + 4 {
            return Err(MediaError::Interchange(format!(
                "Malformed EDL event line: '{trimmed}'."
            )));
        }
        let src_in = smpte_to_frames(tokens[tc_offset], fps)?;
        let rec_in = smpte_to_frames(tokens[tc_offset + 2], fps)?;
        let rec_out = smpte_to_frames(tokens[tc_offset + 3], fps)?;
        events.push(PendingEvent {
            reel,
            channel,
            is_dissolve,
            trans_frames,
            src_in,
            rec_in,
            rec_out,
            clip_name: None,
            asset_id: None,
        });
    }

    if events.is_empty() {
        return Err(MediaError::Interchange(
            "No valid CMX3600 edit events found in EDL.".into(),
        ));
    }

    let mut bus = CommandBus::new(Timeline::new(title, fps, width, height));
    for ev in events {
        let track_id = if ev.channel.to_ascii_uppercase().starts_with('A') {
            "track_a1"
        } else {
            "track_v1"
        };
        let dur = ev.rec_out.saturating_sub(ev.rec_in).max(1);
        let asset_id = ev.asset_id.unwrap_or_else(|| ev.reel.clone());
        let clip_name = ev.clip_name.unwrap_or_else(|| asset_id.clone());
        if !bus.timeline.assets.iter().any(|a| a.id == asset_id) {
            let _ = bus.execute(
                &Command::RegisterAsset {
                    id: asset_id.clone(),
                    path: asset_id.clone(),
                    duration_frames: ev.src_in + dur,
                    width,
                    height,
                    fps,
                },
                false,
            );
        }
        let trans = if ev.is_dissolve && ev.trans_frames > 0 {
            Some((TransitionKind::Dissolve, ev.trans_frames))
        } else {
            None
        };
        add_imported_clip(
            &mut bus,
            &ImportedClipSpec {
                track_id,
                asset_id: &asset_id,
                name: &clip_name,
                start_frame: ev.rec_in,
                duration_frames: dur,
                source_in_frame: ev.src_in,
                transition_in: trans,
            },
        )?;
    }

    Ok(bus.timeline)
}

struct ImportedClipSpec<'a> {
    track_id: &'a str,
    asset_id: &'a str,
    name: &'a str,
    start_frame: u64,
    duration_frames: u64,
    source_in_frame: u64,
    transition_in: Option<(TransitionKind, u64)>,
}

fn add_imported_clip(bus: &mut CommandBus, spec: &ImportedClipSpec<'_>) -> Result<(), MediaError> {
    if spec.duration_frames >= 2 && spec.source_in_frame > 0 {
        bus.execute(
            &Command::OverwriteEdit {
                track_id: spec.track_id.to_string(),
                asset_id: spec.asset_id.to_string(),
                name: Some(spec.name.to_string()),
                source_in_frame: Some(spec.source_in_frame),
                source_out_frame: Some(spec.source_in_frame + spec.duration_frames),
                target_in_frame: spec.start_frame,
                target_out_frame: Some(spec.start_frame + spec.duration_frames),
            },
            false,
        )
        .map_err(|e| MediaError::Interchange(e.message))?;
    } else {
        bus.execute(
            &Command::AddClip {
                track_id: spec.track_id.to_string(),
                asset_id: spec.asset_id.to_string(),
                name: Some(spec.name.to_string()),
                start_frame: spec.start_frame,
                duration_frames: spec.duration_frames.max(1),
            },
            false,
        )
        .map_err(|e| MediaError::Interchange(e.message))?;
    }

    if let Some((kind, trans_dur)) = spec.transition_in {
        if let Some(clip_id) = bus
            .timeline
            .clips
            .iter()
            .rev()
            .find(|c| c.track_id == spec.track_id && c.start_frame == spec.start_frame)
            .map(|c| c.id.clone())
        {
            let _ = bus.execute(
                &Command::SetTransition {
                    clip_id,
                    edge: "in".into(),
                    kind,
                    duration_frames: trans_dur.min(spec.duration_frames),
                },
                false,
            );
        }
    }
    Ok(())
}

fn sanitize_edl_reel(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(8)
        .collect::<String>()
        .to_ascii_uppercase();
    if cleaned.is_empty() {
        "AX".into()
    } else {
        cleaned
    }
}

/// Formats a frame index into SMPTE non-drop-frame `HH:MM:SS:FF`.
#[must_use]
pub fn frames_to_smpte(frames: u64, fps: u32) -> String {
    let fps = u64::from(fps.max(1));
    let ff = frames % fps;
    let total_secs = frames / fps;
    let ss = total_secs % 60;
    let mm = (total_secs / 60) % 60;
    let hh = total_secs / 3600;
    format!("{hh:02}:{mm:02}:{ss:02}:{ff:02}")
}

/// Parses a SMPTE `HH:MM:SS:FF` (or `HH:MM:SS;FF`) timecode string into a frame index.
pub fn smpte_to_frames(tc: &str, fps: u32) -> Result<u64, MediaError> {
    let normalized = tc.replace(';', ":");
    let parts: Vec<&str> = normalized.split(':').collect();
    if parts.len() != 4 {
        return Err(MediaError::Interchange(format!(
            "Invalid SMPTE timecode '{tc}'."
        )));
    }
    let hh = parts[0]
        .parse::<u64>()
        .map_err(|_| MediaError::Interchange(format!("Invalid SMPTE hours in '{tc}'.")))?;
    let mm = parts[1]
        .parse::<u64>()
        .map_err(|_| MediaError::Interchange(format!("Invalid SMPTE minutes in '{tc}'.")))?;
    let ss = parts[2]
        .parse::<u64>()
        .map_err(|_| MediaError::Interchange(format!("Invalid SMPTE seconds in '{tc}'.")))?;
    let ff = parts[3]
        .parse::<u64>()
        .map_err(|_| MediaError::Interchange(format!("Invalid SMPTE frames in '{tc}'.")))?;
    let fps = u64::from(fps.max(1));
    Ok(((hh * 3600 + mm * 60 + ss) * fps) + ff)
}
