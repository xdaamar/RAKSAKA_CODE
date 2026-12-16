use serde_json::Value;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum JsonRepairError {
    #[error("Empty JSON payload")]
    Empty,

    #[error("Failed to parse repaired JSON: {source}; cleaned={cleaned}")]
    ParseFailed {
        source: serde_json::Error,
        cleaned: String,
    },

    #[error("Expected JSON object for tool arguments, got {actual}")]
    NotAnObject { actual: String },

    #[error("Missing required tool argument field: {field}")]
    MissingField { field: String },
}

/// Clean a mildly malformed LLM JSON tool-call string:
/// - Strips markdown ```json ... ``` fences (or extracts the outer JSON object/array)
/// - Converts single-quoted JSON keys/strings to double-quoted strings
/// - Escapes raw/unescaped newlines, carriage returns, and tabs inside strings
/// - Removes trailing commas before `}` or `]`
/// - Parses & returns validated `serde_json::Value`
pub fn repair_tool_json(raw: &str) -> Result<Value, JsonRepairError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(JsonRepairError::Empty);
    }

    let stripped = strip_markdown_fences(trimmed);
    let quoted = normalize_single_quotes(&stripped);
    let escaped = escape_unescaped_control_chars(&quoted);
    let no_trailing = remove_trailing_commas(&escaped);

    serde_json::from_str::<Value>(&no_trailing).map_err(|source| JsonRepairError::ParseFailed {
        source,
        cleaned: no_trailing,
    })
}

/// Repair JSON tool arguments and validate that it is a JSON object containing all `required_fields`.
pub fn repair_and_validate_args(
    raw: &str,
    required_fields: &[&str],
) -> Result<Value, JsonRepairError> {
    let val = repair_tool_json(raw)?;
    let obj = val.as_object().ok_or_else(|| JsonRepairError::NotAnObject {
        actual: json_type_name(&val).to_string(),
    })?;

    for &field in required_fields {
        if !obj.contains_key(field) || obj.get(field).is_some_and(Value::is_null) {
            return Err(JsonRepairError::MissingField {
                field: field.to_string(),
            });
        }
    }

    Ok(val)
}

fn json_type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn strip_markdown_fences(input: &str) -> String {
    let mut s = input.trim();

    if s.starts_with("```") {
        if let Some(first_nl) = s.find('\n') {
            s = &s[first_nl + 1..];
        } else {
            s = s.trim_start_matches('`');
        }
        if let Some(end_idx) = s.rfind("```") {
            s = &s[..end_idx];
        }
        return s.trim().to_string();
    }

    // If there is surrounding prose with an embedded ```json ... ``` block, extract it.
    if let Some(fence_start) = s.find("```") {
        let after_fence = &s[fence_start + 3..];
        if let Some(nl) = after_fence.find('\n') {
            let inner = &after_fence[nl + 1..];
            if let Some(fence_end) = inner.find("```") {
                return inner[..fence_end].trim().to_string();
            }
        }
    }

    s.to_string()
}

fn normalize_single_quotes(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    let mut in_double = false;
    let mut in_single = false;

    while i < chars.len() {
        let c = chars[i];
        if in_double {
            out.push(c);
            if c == '\\' && i + 1 < chars.len() {
                i += 1;
                out.push(chars[i]);
            } else if c == '"' {
                in_double = false;
            }
        } else if in_single {
            if c == '\\' && i + 1 < chars.len() {
                let next = chars[i + 1];
                if next == '\'' {
                    out.push('\'');
                } else {
                    out.push('\\');
                    out.push(next);
                }
                i += 1;
            } else if c == '"' {
                out.push_str("\\\"");
            } else if c == '\'' {
                out.push('"');
                in_single = false;
            } else {
                out.push(c);
            }
        } else if c == '"' {
            in_double = true;
            out.push('"');
        } else if c == '\'' {
            in_single = true;
            out.push('"');
        } else {
            out.push(c);
        }
        i += 1;
    }

    out
}

fn escape_unescaped_control_chars(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_string = false;
    let mut escaped = false;

    for c in input.chars() {
        if in_string {
            if escaped {
                out.push(c);
                escaped = false;
            } else if c == '\\' {
                out.push(c);
                escaped = true;
            } else if c == '"' {
                out.push(c);
                in_string = false;
            } else if c == '\n' {
                out.push_str("\\n");
            } else if c == '\r' {
                out.push_str("\\r");
            } else if c == '\t' {
                out.push_str("\\t");
            } else {
                out.push(c);
            }
        } else {
            if c == '"' {
                in_string = true;
            }
            out.push(c);
        }
    }

    out
}

fn remove_trailing_commas(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    let mut in_string = false;
    let mut escaped = false;

    while i < chars.len() {
        let c = chars[i];
        if in_string {
            out.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
            i += 1;
            continue;
        }

        if c == '"' {
            in_string = true;
            out.push(c);
            i += 1;
            continue;
        }

        if c == ',' {
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            if j < chars.len() && (chars[j] == '}' || chars[j] == ']') {
                // Skip trailing comma
                i += 1;
                continue;
            }
        }

        out.push(c);
        i += 1;
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repairs_markdown_fence_and_trailing_comma() {
        let raw = "```json\n{\n  \"path\": \"src/main.rs\",\n  \"start\": 1,\n}\n```";
        let val = repair_and_validate_args(raw, &["path", "start"]).unwrap();
        assert_eq!(val["path"], "src/main.rs");
        assert_eq!(val["start"], 1);
    }

    #[test]
    fn repairs_single_quotes_and_unescaped_newlines() {
        let raw = "{\n  'tool': 'apply_patch',\n  'content': \"line1\nline2\",\n}";
        let val = repair_and_validate_args(raw, &["tool", "content"]).unwrap();
        assert_eq!(val["tool"], "apply_patch");
        assert_eq!(val["content"], "line1\nline2");
    }

    #[test]
    fn preserves_commas_inside_strings() {
        let raw = r#"{"msg": "hello, } world", "arr": [1, 2,]}"#;
        let val = repair_tool_json(raw).unwrap();
        assert_eq!(val["msg"], "hello, } world");
        assert_eq!(val["arr"], serde_json::json!([1, 2]));
    }

    #[test]
    fn rejects_missing_required_field() {
        let raw = r#"{"path": "a.rs"}"#;
        let err = repair_and_validate_args(raw, &["path", "end_line"]).unwrap_err();
        assert!(matches!(err, JsonRepairError::MissingField { .. }));
    }
}
