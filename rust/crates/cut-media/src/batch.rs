//! Batch rendering data loaders (CSV, JSON, HTTP) and deterministic render queue.

use crate::cache::{sha256_hex, RenderCache};
use crate::streaming::{
    stream_encode_frames, StreamEncodeConfig, StreamEncodeReport, StreamProgress,
};
use crate::MediaError;
use cut_audio::AudioBuffer;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Parses RFC 4180 CSV text (header row + data rows) into deterministic JSON object rows.
///
/// Numeric and boolean cells are preserved as strings unless explicitly coerced by the caller,
/// except clean JSON numbers/booleans are parsed when unquoted so template props work seamlessly.
pub fn parse_csv_rows(csv: &str) -> Result<Vec<Value>, MediaError> {
    let records = parse_rfc4180_records(csv)?;
    if records.is_empty() {
        return Err(MediaError::Batch("CSV input is empty.".into()));
    }
    let headers = &records[0];
    if headers.is_empty() || headers.iter().all(|(h, _)| h.trim().is_empty()) {
        return Err(MediaError::Batch(
            "CSV header row contains no column names.".into(),
        ));
    }

    let mut rows = Vec::with_capacity(records.len().saturating_sub(1));
    for record in records.iter().skip(1) {
        if record.len() == 1 && record[0].0.trim().is_empty() && !record[0].1 {
            continue;
        }
        let mut obj = Map::new();
        for (idx, (header, _)) in headers.iter().enumerate() {
            let key = header.trim().to_string();
            if key.is_empty() {
                continue;
            }
            let (raw_val, was_quoted) = record
                .get(idx)
                .map(|(s, q)| (s.as_str(), *q))
                .unwrap_or(("", false));
            let json_val = if was_quoted {
                Value::String(raw_val.to_string())
            } else {
                infer_unquoted_csv_value(raw_val)
            };
            obj.insert(key, json_val);
        }
        rows.push(Value::Object(obj));
    }
    Ok(rows)
}

fn infer_unquoted_csv_value(raw: &str) -> Value {
    let t = raw.trim();
    if t.eq_ignore_ascii_case("true") {
        return Value::Bool(true);
    }
    if t.eq_ignore_ascii_case("false") {
        return Value::Bool(false);
    }
    if let Ok(i) = t.parse::<i64>() {
        return Value::Number(i.into());
    }
    if let Ok(f) = t.parse::<f64>() {
        if let Some(n) = serde_json::Number::from_f64(f) {
            return Value::Number(n);
        }
    }
    Value::String(raw.to_string())
}

fn parse_rfc4180_records(csv: &str) -> Result<Vec<Vec<(String, bool)>>, MediaError> {
    let mut records: Vec<Vec<(String, bool)>> = Vec::new();
    let mut current_row: Vec<(String, bool)> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut was_quoted = false;

    let mut chars = csv.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(c);
            }
        } else {
            match c {
                '"' if field.is_empty() => {
                    in_quotes = true;
                    was_quoted = true;
                }
                ',' => {
                    current_row.push((std::mem::take(&mut field), was_quoted));
                    was_quoted = false;
                }
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    current_row.push((std::mem::take(&mut field), was_quoted));
                    was_quoted = false;
                    records.push(std::mem::take(&mut current_row));
                }
                '\n' => {
                    current_row.push((std::mem::take(&mut field), was_quoted));
                    was_quoted = false;
                    records.push(std::mem::take(&mut current_row));
                }
                other => field.push(other),
            }
        }
    }

    if in_quotes {
        return Err(MediaError::Batch(
            "Unterminated quoted field in CSV input.".into(),
        ));
    }
    if !field.is_empty() || !current_row.is_empty() {
        current_row.push((field, was_quoted));
        records.push(current_row);
    }
    Ok(records)
}

/// Parses a JSON array of objects (or `{"rows": [...]}`) into batch render rows.
pub fn parse_json_rows(json_str: &str) -> Result<Vec<Value>, MediaError> {
    let parsed: Value = serde_json::from_str(json_str)
        .map_err(|e| MediaError::Batch(format!("Invalid batch JSON: {e}")))?;
    if let Some(arr) = parsed.as_array() {
        return Ok(arr.clone());
    }
    if let Some(arr) = parsed.get("rows").and_then(Value::as_array) {
        return Ok(arr.clone());
    }
    Err(MediaError::Batch(
        "Batch JSON must be an array of objects or an object containing a 'rows' array.".into(),
    ))
}

/// Loads batch rows from a local `.csv`/`.json` path or an `http://` JSON/CSV endpoint.
pub fn load_batch_rows(source: &str) -> Result<Vec<Value>, MediaError> {
    if source.starts_with("http://") {
        let body = http_get_plain(source)?;
        if body.trim_start().starts_with('[') || body.trim_start().starts_with('{') {
            parse_json_rows(&body)
        } else {
            parse_csv_rows(&body)
        }
    } else if source.starts_with("https://") {
        Err(MediaError::Batch(
            "HTTPS batch endpoints require a local proxy or pre-fetched JSON/CSV file in zero-TLS mode."
                .into(),
        ))
    } else {
        let path = Path::new(source);
        let raw = std::fs::read_to_string(path)?;
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext == "json" {
            parse_json_rows(&raw)
        } else if ext == "csv" {
            parse_csv_rows(&raw)
        } else if raw.trim_start().starts_with('[') || raw.trim_start().starts_with('{') {
            parse_json_rows(&raw)
        } else {
            parse_csv_rows(&raw)
        }
    }
}

/// Minimal pure-Rust HTTP/1.1 GET for `http://host:port/path` batch row endpoints.
fn http_get_plain(url: &str) -> Result<String, MediaError> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| MediaError::Batch(format!("Expected http:// URL, got '{url}'.")))?;
    let (host_port, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    let addr = if host_port.contains(':') {
        host_port.to_string()
    } else {
        format!("{host_port}:80")
    };
    let mut stream = TcpStream::connect(&addr)
        .map_err(|e| MediaError::Batch(format!("Failed to connect to '{addr}': {e}")))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host_port}\r\nConnection: close\r\nUser-Agent: cut-batch/0.1\r\n\r\n"
    );
    stream.write_all(req.as_bytes())?;
    let mut response = Vec::new();
    stream.read_to_end(&mut response)?;
    let text = String::from_utf8_lossy(&response);
    let Some((head, body)) = text.split_once("\r\n\r\n") else {
        return Err(MediaError::Batch(
            "Malformed HTTP response from batch source.".into(),
        ));
    };
    let status_line = head.lines().next().unwrap_or("");
    if !status_line.contains(" 200 ") {
        return Err(MediaError::Batch(format!(
            "HTTP batch endpoint returned non-200 status: {status_line}"
        )));
    }
    Ok(body.to_string())
}

/// Merges base template props with per-row overrides deterministically.
#[must_use]
pub fn merge_template_props(base: &Value, row: &Value) -> Value {
    match (base, row) {
        (Value::Object(b), Value::Object(r)) => {
            let mut merged = b.clone();
            for (k, v) in r {
                merged.insert(k.clone(), v.clone());
            }
            Value::Object(merged)
        }
        (_, r) => r.clone(),
    }
}

/// Per-row progress event emitted by `run_batch_render_queue`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchRowProgress {
    pub row_index: usize,
    pub total_rows: usize,
    pub output_path: PathBuf,
    pub frame_progress: StreamProgress,
}

/// Deterministic summary for one rendered row in a batch queue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchRowResult {
    pub row_index: usize,
    pub props: Value,
    pub output_path: PathBuf,
    pub output_sha256: String,
    pub frames_rendered: u64,
    pub cache_hits: u64,
}

/// Final summary report for a completed batch render queue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchRenderReport {
    pub total_rows: usize,
    pub completed_rows: usize,
    pub batch_sha256: String,
    pub items: Vec<BatchRowResult>,
}

/// Configuration struct for `run_batch_render_queue`.
pub struct BatchRenderSpec<'a> {
    pub rows: &'a [Value],
    pub base_props: &'a Value,
    pub base_config: &'a StreamEncodeConfig,
    pub output_dir: &'a Path,
    pub file_prefix: &'a str,
    pub extension: &'a str,
    pub cache: Option<&'a RenderCache>,
    pub cancel: Option<&'a Arc<AtomicBool>>,
}

/// Runs a deterministic batch render queue over `rows x template`, producing one output per row
/// with deterministic SHA-256 hashes, progress callbacks, shared `RenderCache`, and cancellation.
pub fn run_batch_render_queue<F, P>(
    spec: &BatchRenderSpec<'_>,
    render_row_frame: F,
    mut on_progress: P,
) -> Result<BatchRenderReport, MediaError>
where
    F: Fn(usize, &Value, u64) -> Result<Vec<u8>, MediaError> + Send + Sync,
    P: FnMut(BatchRowProgress),
{
    if spec.rows.is_empty() {
        return Err(MediaError::Batch(
            "Batch render queue has zero rows.".into(),
        ));
    }
    std::fs::create_dir_all(spec.output_dir)?;

    let mut items = Vec::with_capacity(spec.rows.len());
    let mut aggregate_hash_input = Vec::new();
    let total_rows = spec.rows.len();

    for (row_idx, row) in spec.rows.iter().enumerate() {
        if let Some(flag) = spec.cancel {
            if flag.load(Ordering::Relaxed) {
                return Err(MediaError::Cancelled);
            }
        }
        let merged_props = merge_template_props(spec.base_props, row);
        let props_json = serde_json::to_string(&merged_props).unwrap_or_default();
        let mut row_cfg = spec.base_config.clone();
        row_cfg.scene_fingerprint = format!(
            "{}:row_{}:{}",
            spec.base_config.scene_fingerprint,
            row_idx,
            sha256_hex(props_json.as_bytes())
        );

        let slug = row
            .get("id")
            .or_else(|| row.get("slug"))
            .and_then(Value::as_str)
            .map(sanitize_slug)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("{row_idx:04}"));
        let out_path = spec
            .output_dir
            .join(format!("{}_{slug}.{}", spec.file_prefix, spec.extension));

        let audio_none: Option<&AudioBuffer> = None;
        let report: StreamEncodeReport = stream_encode_frames(
            &row_cfg,
            &out_path,
            audio_none,
            spec.cache,
            spec.cancel,
            |frame_idx| render_row_frame(row_idx, &merged_props, frame_idx),
            |fp| {
                on_progress(BatchRowProgress {
                    row_index: row_idx,
                    total_rows,
                    output_path: out_path.clone(),
                    frame_progress: fp,
                });
            },
        )?;

        aggregate_hash_input.extend_from_slice(report.output_sha256.as_bytes());
        items.push(BatchRowResult {
            row_index: row_idx,
            props: merged_props,
            output_path: out_path,
            output_sha256: report.output_sha256,
            frames_rendered: report.frames_rendered,
            cache_hits: report.cache_hits,
        });
    }

    Ok(BatchRenderReport {
        total_rows,
        completed_rows: items.len(),
        batch_sha256: sha256_hex(&aggregate_hash_input),
        items,
    })
}

fn sanitize_slug(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(48)
        .collect()
}
