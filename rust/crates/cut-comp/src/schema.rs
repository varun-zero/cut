use crate::error::CompError;
use crate::math::parse_css_color;
use serde_json::Value;

/// Validates composition input props against a JSON Schema subset supporting:
/// - `string` (including `minLength`, `maxLength`, `format: "color"` / `x-cut-type: "color"`)
/// - `number` and `integer` (including `minimum`, `maximum`)
/// - `boolean`
/// - `enum` (explicit allowed JSON values)
/// - `array` (including `items`, `minItems`, `maxItems`)
/// - `object` (including `properties`, `required`, `additionalProperties`)
/// - `x-cut-type: "matrix2d"` (6 finite numbers) and `x-cut-type: "matrix3d"` (16 finite numbers)
/// - `color` (shorthand `type: "color"` or `format: "color"`)
pub fn validate_props_against_schema(props: &Value, schema: &Value) -> Result<(), CompError> {
    validate_node(props, schema, "$")
}

fn validate_node(value: &Value, schema: &Value, path: &str) -> Result<(), CompError> {
    let Some(obj) = schema.as_object() else {
        return Ok(());
    };

    if let Some(allowed) = obj.get("enum").and_then(Value::as_array) {
        if !allowed.iter().any(|candidate| candidate == value) {
            return Err(CompError::SchemaValidation {
                path: path.to_string(),
                message: format!("Value {value} is not in allowed enum set."),
            });
        }
        return Ok(());
    }

    let custom_type = obj
        .get("x-cut-type")
        .and_then(Value::as_str)
        .or_else(|| obj.get("format").and_then(Value::as_str));

    if let Some("matrix2d") = custom_type {
        return validate_matrix(value, 6, "matrix2d", path);
    }
    if let Some("matrix3d") = custom_type {
        return validate_matrix(value, 16, "matrix3d", path);
    }

    let type_name = obj.get("type").and_then(Value::as_str).unwrap_or("");
    if type_name == "color" || custom_type == Some("color") {
        let Some(s) = value.as_str() else {
            return Err(CompError::SchemaValidation {
                path: path.to_string(),
                message: "Expected CSS color string.".to_string(),
            });
        };
        if parse_css_color(s).is_none() {
            return Err(CompError::SchemaValidation {
                path: path.to_string(),
                message: format!("Invalid CSS color '{s}'."),
            });
        }
        return Ok(());
    }

    if type_name == "matrix2d" {
        return validate_matrix(value, 6, "matrix2d", path);
    }
    if type_name == "matrix3d" {
        return validate_matrix(value, 16, "matrix3d", path);
    }

    match type_name {
        "string" => {
            let Some(s) = value.as_str() else {
                return Err(CompError::SchemaValidation {
                    path: path.to_string(),
                    message: "Expected string.".to_string(),
                });
            };
            if let Some(min_len) = obj.get("minLength").and_then(Value::as_u64) {
                if (s.chars().count() as u64) < min_len {
                    return Err(CompError::SchemaValidation {
                        path: path.to_string(),
                        message: format!("String length must be >= {min_len}."),
                    });
                }
            }
            if let Some(max_len) = obj.get("maxLength").and_then(Value::as_u64) {
                if (s.chars().count() as u64) > max_len {
                    return Err(CompError::SchemaValidation {
                        path: path.to_string(),
                        message: format!("String length must be <= {max_len}."),
                    });
                }
            }
        }
        "number" => {
            let Some(n) = value.as_f64() else {
                return Err(CompError::SchemaValidation {
                    path: path.to_string(),
                    message: "Expected finite number.".to_string(),
                });
            };
            if !n.is_finite() {
                return Err(CompError::SchemaValidation {
                    path: path.to_string(),
                    message: "Number must be finite.".to_string(),
                });
            }
            validate_numeric_bounds(n, obj, path)?;
        }
        "integer" => {
            let Some(n) = value.as_f64() else {
                return Err(CompError::SchemaValidation {
                    path: path.to_string(),
                    message: "Expected integer.".to_string(),
                });
            };
            if !n.is_finite() || n.fract().abs() > 1e-9 {
                return Err(CompError::SchemaValidation {
                    path: path.to_string(),
                    message: format!("Expected integer, got {n}."),
                });
            }
            validate_numeric_bounds(n, obj, path)?;
        }
        "boolean" => {
            if !value.is_boolean() {
                return Err(CompError::SchemaValidation {
                    path: path.to_string(),
                    message: "Expected boolean.".to_string(),
                });
            }
        }
        "array" => {
            let Some(arr) = value.as_array() else {
                return Err(CompError::SchemaValidation {
                    path: path.to_string(),
                    message: "Expected array.".to_string(),
                });
            };
            if let Some(min_items) = obj.get("minItems").and_then(Value::as_u64) {
                if (arr.len() as u64) < min_items {
                    return Err(CompError::SchemaValidation {
                        path: path.to_string(),
                        message: format!("Array must have at least {min_items} items."),
                    });
                }
            }
            if let Some(max_items) = obj.get("maxItems").and_then(Value::as_u64) {
                if (arr.len() as u64) > max_items {
                    return Err(CompError::SchemaValidation {
                        path: path.to_string(),
                        message: format!("Array must have at most {max_items} items."),
                    });
                }
            }
            if let Some(item_schema) = obj.get("items") {
                for (i, item) in arr.iter().enumerate() {
                    let child_path = format!("{path}[{i}]");
                    validate_node(item, item_schema, &child_path)?;
                }
            }
        }
        "object" | "" => {
            let has_obj_rules = obj.contains_key("properties")
                || obj.contains_key("required")
                || type_name == "object";
            if has_obj_rules {
                let Some(map) = value.as_object() else {
                    return Err(CompError::SchemaValidation {
                        path: path.to_string(),
                        message: "Expected object.".to_string(),
                    });
                };
                if let Some(req) = obj.get("required").and_then(Value::as_array) {
                    for key_val in req {
                        if let Some(key) = key_val.as_str() {
                            if !map.contains_key(key) {
                                return Err(CompError::SchemaValidation {
                                    path: format!("{path}.{key}"),
                                    message: format!("Missing required property '{key}'."),
                                });
                            }
                        }
                    }
                }
                let prop_schemas = obj.get("properties").and_then(Value::as_object);
                let disallow_additional = obj
                    .get("additionalProperties")
                    .and_then(Value::as_bool)
                    == Some(false);
                for (k, v) in map {
                    let child_path = format!("{path}.{k}");
                    if let Some(ps) = prop_schemas.and_then(|p| p.get(k)) {
                        validate_node(v, ps, &child_path)?;
                    } else if disallow_additional {
                        return Err(CompError::SchemaValidation {
                            path: child_path,
                            message: format!("Additional property '{k}' is not allowed."),
                        });
                    }
                }
            }
        }
        other => {
            return Err(CompError::SchemaValidation {
                path: path.to_string(),
                message: format!("Unsupported schema type '{other}'."),
            });
        }
    }

    Ok(())
}

fn validate_numeric_bounds(
    n: f64,
    obj: &serde_json::Map<String, Value>,
    path: &str,
) -> Result<(), CompError> {
    if let Some(min) = obj.get("minimum").and_then(Value::as_f64) {
        if n < min {
            return Err(CompError::SchemaValidation {
                path: path.to_string(),
                message: format!("Value {n} is below minimum {min}."),
            });
        }
    }
    if let Some(max) = obj.get("maximum").and_then(Value::as_f64) {
        if n > max {
            return Err(CompError::SchemaValidation {
                path: path.to_string(),
                message: format!("Value {n} exceeds maximum {max}."),
            });
        }
    }
    Ok(())
}

fn validate_matrix(value: &Value, expected_len: usize, label: &str, path: &str) -> Result<(), CompError> {
    let Some(arr) = value.as_array() else {
        return Err(CompError::SchemaValidation {
            path: path.to_string(),
            message: format!("Expected {label} array of {expected_len} numbers."),
        });
    };
    if arr.len() != expected_len {
        return Err(CompError::SchemaValidation {
            path: path.to_string(),
            message: format!("Expected {expected_len} numbers for {label}, got {}.", arr.len()),
        });
    }
    for (idx, item) in arr.iter().enumerate() {
        let ok = item.as_f64().is_some_and(f64::is_finite);
        if !ok {
            return Err(CompError::SchemaValidation {
                path: format!("{path}[{idx}]"),
                message: format!("Expected finite number in {label}."),
            });
        }
    }
    Ok(())
}

/// Safely rewrites the `defaultProps={...}` JSX attribute (or `defaultProps: {...}` object field)
/// inside a TSX/TS source string with deterministically formatted JSON while preserving all
/// surrounding formatting, comments, and syntax validity.
///
/// If `composition_id` is `Some(id)`, targets the `defaultProps` belonging to the `<Composition`
/// or `<Still` element whose `id` matches `id`; otherwise rewrites the first `defaultProps`
/// literal found.
pub fn write_back_default_props(
    source: &str,
    composition_id: Option<&str>,
    new_props: &Value,
) -> Result<String, CompError> {
    if !new_props.is_object() {
        return Err(CompError::WriteBack(
            "defaultProps must be a JSON object.".to_string(),
        ));
    }

    let search_start = if let Some(target_id) = composition_id {
        find_composition_anchor(source, target_id).ok_or_else(|| {
            CompError::WriteBack(format!(
                "Could not locate Composition or Still with id '{target_id}' in source."
            ))
        })?
    } else {
        0
    };

    let rel_idx = source[search_start..]
        .find("defaultProps")
        .ok_or_else(|| {
            CompError::WriteBack("No defaultProps attribute or property found in source.".into())
        })?;
    let attr_start = search_start + rel_idx;

    let bytes = source.as_bytes();
    let mut i = attr_start + "defaultProps".len();
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }

    if i >= bytes.len() {
        return Err(CompError::WriteBack(
            "Unexpected end of file after defaultProps.".into(),
        ));
    }

    let is_jsx_attr = bytes[i] == b'=';
    let is_obj_prop = bytes[i] == b':';
    if !is_jsx_attr && !is_obj_prop {
        return Err(CompError::WriteBack(
            "Expected '=' or ':' after defaultProps.".into(),
        ));
    }
    i += 1;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }

    if is_jsx_attr {
        // Expect `defaultProps={{ ... }}`
        if i >= bytes.len() || bytes[i] != b'{' {
            return Err(CompError::WriteBack(
                "Expected JSX expression '{' after defaultProps=.".into(),
            ));
        }
        let outer_open = i;
        let outer_close = find_matching_brace(source, outer_open).ok_or_else(|| {
            CompError::WriteBack("Unbalanced braces in defaultProps={...} expression.".into())
        })?;
        let formatted = serde_json::to_string_pretty(new_props)
            .map_err(|e| CompError::WriteBack(e.to_string()))?;
        let mut out = String::with_capacity(source.len() + formatted.len());
        out.push_str(&source[..outer_open]);
        out.push('{');
        out.push_str(&formatted);
        out.push('}');
        out.push_str(&source[outer_close + 1..]);
        Ok(out)
    } else {
        // Expect `defaultProps: { ... }`
        if i >= bytes.len() || bytes[i] != b'{' {
            return Err(CompError::WriteBack(
                "Expected object literal '{' after defaultProps:.".into(),
            ));
        }
        let open = i;
        let close = find_matching_brace(source, open).ok_or_else(|| {
            CompError::WriteBack("Unbalanced braces in defaultProps: {...}.".into())
        })?;
        let formatted = serde_json::to_string_pretty(new_props)
            .map_err(|e| CompError::WriteBack(e.to_string()))?;
        let mut out = String::with_capacity(source.len() + formatted.len());
        out.push_str(&source[..open]);
        out.push_str(&formatted);
        out.push_str(&source[close + 1..]);
        Ok(out)
    }
}

fn find_composition_anchor(source: &str, target_id: &str) -> Option<usize> {
    let patterns = [
        format!("id=\"{target_id}\""),
        format!("id='{target_id}'"),
        format!("id={{\"{target_id}\"}}"),
        format!("id={{'{target_id}'}}"),
    ];
    for pat in &patterns {
        if let Some(pos) = source.find(pat) {
            return Some(pos);
        }
    }
    None
}

fn find_matching_brace(source: &str, open_idx: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    if bytes.get(open_idx) != Some(&b'{') {
        return None;
    }
    let mut depth = 0usize;
    let mut i = open_idx;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\'' || b == b'"' || b == b'`' {
            let quote = b;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i += 2;
            continue;
        }
        if b == b'{' {
            depth += 1;
        } else if b == b'}' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

/// Extracted `<Sequence ...>` timing metadata from TSX/JSX source for the Studio in-composition
/// timeline editor.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SequenceSpan {
    /// Zero-based occurrence index of the `<Sequence` element in source order.
    pub index: usize,
    /// Optional human-readable `name="..."` attribute.
    pub name: Option<String>,
    /// Start frame (`from={...}`, defaults to `0`).
    pub from: i64,
    /// Optional duration (`durationInFrames={...}`).
    pub duration_in_frames: Option<u64>,
}

/// Scans a TSX/JSX source string and returns every `<Sequence ...>` element's timing metadata
/// in deterministic source order.
#[must_use]
pub fn extract_sequence_spans(source: &str) -> Vec<SequenceSpan> {
    let mut spans = Vec::new();
    for (idx, (tag_start, tag_end)) in find_sequence_open_tags(source).into_iter().enumerate() {
        let tag_slice = &source[tag_start..tag_end];
        let name = extract_jsx_string_attr(tag_slice, "name");
        let from = extract_jsx_int_attr(tag_slice, "from").unwrap_or(0);
        let duration_in_frames = extract_jsx_int_attr(tag_slice, "durationInFrames")
            .and_then(|v| u64::try_from(v).ok());
        spans.push(SequenceSpan {
            index: idx,
            name,
            from,
            duration_in_frames,
        });
    }
    spans
}

/// Safely rewrites `from={...}` (and optionally `durationInFrames={...}`) on the
/// `sequence_index`-th `<Sequence ...>` JSX opening tag in `source` while preserving all
/// surrounding formatting, comments, and sibling attributes.
pub fn write_back_sequence_timing(
    source: &str,
    sequence_index: usize,
    new_from: i64,
    new_duration_in_frames: Option<u64>,
) -> Result<String, CompError> {
    let tags = find_sequence_open_tags(source);
    let Some(&(tag_start, tag_end)) = tags.get(sequence_index) else {
        return Err(CompError::WriteBack(format!(
            "Sequence index {sequence_index} out of range (found {} <Sequence> tags).",
            tags.len()
        )));
    };
    let original_tag = &source[tag_start..tag_end];
    let mut updated_tag = replace_or_insert_jsx_num_attr(original_tag, "from", new_from)?;
    if let Some(dur) = new_duration_in_frames {
        let dur_i64 = i64::try_from(dur).map_err(|_| {
            CompError::WriteBack(format!("durationInFrames {dur} exceeds supported range."))
        })?;
        updated_tag = replace_or_insert_jsx_num_attr(&updated_tag, "durationInFrames", dur_i64)?;
    }

    let mut out = String::with_capacity(source.len() + 32);
    out.push_str(&source[..tag_start]);
    out.push_str(&updated_tag);
    out.push_str(&source[tag_end..]);
    Ok(out)
}

fn find_sequence_open_tags(source: &str) -> Vec<(usize, usize)> {
    let bytes = source.as_bytes();
    let needle = b"<Sequence";
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + needle.len() <= bytes.len() {
        if &bytes[i..i + needle.len()] == needle {
            let after = bytes.get(i + needle.len()).copied();
            let valid_boundary = after.is_none_or(|b| {
                b.is_ascii_whitespace() || b == b'>' || b == b'/'
            });
            if valid_boundary {
                if let Some(tag_end) = find_jsx_tag_end(source, i) {
                    out.push((i, tag_end));
                    i = tag_end;
                    continue;
                }
            }
        }
        i += 1;
    }
    out
}

fn find_jsx_tag_end(source: &str, open_lt: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut i = open_lt + 1;
    let mut brace_depth = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' || b == b'\'' || b == b'`' {
            let q = b;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == q {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if b == b'{' {
            brace_depth += 1;
        } else if b == b'}' {
            brace_depth = brace_depth.saturating_sub(1);
        } else if b == b'>' && brace_depth == 0 {
            return Some(i + 1);
        }
        i += 1;
    }
    None
}

fn find_attr_span(tag: &str, attr: &str) -> Option<(usize, usize)> {
    let bytes = tag.as_bytes();
    let needle = attr.as_bytes();
    let mut i = 0usize;
    while i + needle.len() <= bytes.len() {
        let b = bytes[i];
        if b == b'"' || b == b'\'' {
            let q = b;
            i += 1;
            while i < bytes.len() && bytes[i] != q {
                if bytes[i] == b'\\' {
                    i += 2;
                } else {
                    i += 1;
                }
            }
            i = (i + 1).min(bytes.len());
            continue;
        }
        if &bytes[i..i + needle.len()] == needle {
            let prev_ok = i == 0
                || bytes[i - 1].is_ascii_whitespace()
                || bytes[i - 1] == b'<';
            let mut j = i + needle.len();
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if prev_ok && j < bytes.len() && bytes[j] == b'=' {
                j += 1;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j >= bytes.len() {
                    return None;
                }
                if bytes[j] == b'{' {
                    let close = find_matching_brace(tag, j)?;
                    return Some((i, close + 1));
                }
                if bytes[j] == b'"' || bytes[j] == b'\'' {
                    let q = bytes[j];
                    let mut k = j + 1;
                    while k < bytes.len() {
                        if bytes[k] == b'\\' {
                            k += 2;
                            continue;
                        }
                        if bytes[k] == q {
                            return Some((i, k + 1));
                        }
                        k += 1;
                    }
                }
            }
        }
        i += 1;
    }
    None
}

fn extract_jsx_string_attr(tag: &str, attr: &str) -> Option<String> {
    let (start, end) = find_attr_span(tag, attr)?;
    let slice = &tag[start..end];
    let (_, rhs) = slice.split_once('=')?;
    let trimmed = rhs.trim();
    if let Some(inner) = trimmed
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .or_else(|| trimmed.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')))
    {
        return Some(inner.to_string());
    }
    if let Some(inner) = trimmed.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
        let t = inner.trim();
        if let Some(s) = t
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .or_else(|| t.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')))
        {
            return Some(s.to_string());
        }
    }
    None
}

fn extract_jsx_int_attr(tag: &str, attr: &str) -> Option<i64> {
    let (start, end) = find_attr_span(tag, attr)?;
    let slice = &tag[start..end];
    let (_, rhs) = slice.split_once('=')?;
    let trimmed = rhs.trim();
    let inner = trimmed
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .unwrap_or(trimmed)
        .trim();
    inner.parse::<i64>().ok()
}

fn replace_or_insert_jsx_num_attr(
    tag: &str,
    attr: &str,
    value: i64,
) -> Result<String, CompError> {
    let replacement = format!("{attr}={{{value}}}");
    if let Some((start, end)) = find_attr_span(tag, attr) {
        let mut out = String::with_capacity(tag.len() + replacement.len());
        out.push_str(&tag[..start]);
        out.push_str(&replacement);
        out.push_str(&tag[end..]);
        return Ok(out);
    }
    let insert_pos = if tag.ends_with("/>") {
        tag.len() - 2
    } else if tag.ends_with('>') {
        tag.len() - 1
    } else {
        return Err(CompError::WriteBack(
            "Malformed <Sequence> opening tag.".into(),
        ));
    };
    let mut out = String::with_capacity(tag.len() + replacement.len() + 2);
    out.push_str(&tag[..insert_pos]);
    out.push(' ');
    out.push_str(&replacement);
    out.push_str(&tag[insert_pos..]);
    Ok(out)
}

