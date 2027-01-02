use serde_json::{Value, json};

pub const OVERRUN: f64 = 0.5;
pub const SKETCH_CREATE: &str = "sketch.create";
pub const SKETCH_REF: &str = "$sketch";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanError {
    Field { field: &'static str, reason: String },
}

pub fn field(field: &'static str, reason: impl Into<String>) -> PlanError {
    PlanError::Field {
        field,
        reason: reason.into(),
    }
}

pub fn round(v: f64) -> f64 {
    let r = (v * 1e9).round() / 1e9;
    if r == 0.0 { 0.0 } else { r }
}

pub fn object(params: &Value) -> Result<(), PlanError> {
    if params.is_object() {
        Ok(())
    } else {
        Err(field("params", "must be an object"))
    }
}

pub fn number(
    params: &Value,
    key: &'static str,
    default: f64,
    range: (f64, f64),
) -> Result<f64, PlanError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => {
            let n = v.as_f64().ok_or_else(|| field(key, "must be a number"))?;
            if n.is_finite() && n >= range.0 && n <= range.1 {
                Ok(n)
            } else {
                Err(field(
                    key,
                    format!("must be between {} and {}", range.0, range.1),
                ))
            }
        }
    }
}

pub fn integer(
    params: &Value,
    key: &'static str,
    default: u32,
    range: (u32, u32),
) -> Result<u32, PlanError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => {
            let n = v
                .as_f64()
                .filter(|n| n.is_finite() && n.fract() == 0.0)
                .ok_or_else(|| field(key, "must be a whole number"))?;
            if n >= f64::from(range.0) && n <= f64::from(range.1) {
                Ok(n as u32)
            } else {
                Err(field(
                    key,
                    format!("must be between {} and {}", range.0, range.1),
                ))
            }
        }
    }
}

pub fn string_opt(
    params: &Value,
    key: &'static str,
    default: &str,
    max_len: usize,
) -> Result<String, PlanError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(default.to_string()),
        Some(v) => {
            let s = v.as_str().ok_or_else(|| field(key, "must be a string"))?;
            if s.len() > max_len {
                return Err(field(key, format!("must be at most {max_len} characters")));
            }
            Ok(s.to_string())
        }
    }
}

pub fn string_nonempty(
    params: &Value,
    key: &'static str,
    default: &str,
    max_len: usize,
) -> Result<String, PlanError> {
    let s = string_opt(params, key, default, max_len)?;
    if s.trim().is_empty() {
        return Err(field(key, "must not be empty"));
    }
    Ok(s)
}

pub fn choice(
    params: &Value,
    key: &'static str,
    default: &str,
    allowed: &[&str],
) -> Result<String, PlanError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(default.to_string()),
        Some(v) => {
            let s = v.as_str().ok_or_else(|| field(key, "must be a string"))?;
            if allowed.contains(&s) {
                Ok(s.to_string())
            } else {
                Err(field(
                    key,
                    format!("must be one of: {}", allowed.join(", ")),
                ))
            }
        }
    }
}

/// The sketch of the picked profiles and their indices in it. The app sends the sketch's id;
/// a script may name it, and without an index the whole sketch is meant.
pub fn selection_sketch(params: &Value, key: &'static str) -> Result<(Value, Vec<u64>), PlanError> {
    let arr = params
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| field(key, "select at least one closed profile"))?;
    let named = |v: &Value| v.is_u64() || v.as_str().is_some_and(|s| !s.is_empty());
    let mut sketch: Option<Value> = None;
    let mut indices = Vec::new();
    for item in arr {
        let found = if item.is_string() {
            Some(item)
        } else {
            ["sketch", "sketch_name", "name", "id"].iter().find_map(|k| item.get(*k).filter(|v| named(v)))
        };
        let Some(found) = found.filter(|v| named(v)) else { continue };
        if sketch.get_or_insert_with(|| found.clone()) != found {
            return Err(field(key, "pick profiles of one sketch only"));
        }
        indices.extend(item.get("index").and_then(Value::as_u64));
    }
    sketch
        .map(|s| (s, indices))
        .ok_or_else(|| field(key, "select at least one closed profile"))
}

pub fn max_x(measure: &Value) -> Option<f64> {
    measure
        .get("bodies")?
        .as_array()?
        .iter()
        .filter_map(|b| b.get("bbox")?.get("max")?.get(0)?.as_f64())
        .reduce(f64::max)
}

pub fn origin_x(measure: &Value) -> f64 {
    round(max_x(measure).map(|x| x + 20.0).unwrap_or(0.0))
}

pub fn sketch_id(reply: &Value) -> Option<Value> {
    reply
        .get("sketch")
        .or_else(|| reply.get("id"))
        .or_else(|| reply.get("name"))
        .cloned()
}

pub fn resolve_sketch_refs(val: &mut Value, sketches: &[Value]) -> Result<(), PlanError> {
    match val {
        Value::String(s) if s == SKETCH_REF => {
            *val = sketches
                .last()
                .cloned()
                .ok_or_else(|| field("sketch", "no open sketch"))?;
        }
        Value::String(s) if s.starts_with("$sketch:") => {
            let idx: usize = s[8..]
                .parse()
                .map_err(|_| field("sketch", "invalid sketch index"))?;
            *val = sketches
                .get(idx)
                .cloned()
                .ok_or_else(|| field("sketch", format!("missing sketch #{idx}")))?;
        }
        Value::Array(arr) => {
            for item in arr {
                resolve_sketch_refs(item, sketches)?;
            }
        }
        Value::Object(map) => {
            for (_, v) in map.iter_mut() {
                resolve_sketch_refs(v, sketches)?;
            }
        }
        _ => {}
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub command: &'static str,
    pub params: Value,
    pub part: usize,
    pub creates: bool,
}

pub const NO_BODY: usize = usize::MAX;

pub fn xy_sketch_step(origin: [f64; 3]) -> Step {
    Step {
        command: SKETCH_CREATE,
        params: json!({
            "plane": {
                "origin": origin.map(round),
                "x_dir": [1.0, 0.0, 0.0],
                "y_dir": [0.0, 1.0, 0.0],
            }
        }),
        part: NO_BODY,
        creates: false,
    }
}

pub fn finish_sketch_step() -> Step {
    Step {
        command: "sketch.finish",
        params: json!({}),
        part: NO_BODY,
        creates: false,
    }
}

pub fn block_step(
    part: usize,
    creates: bool,
    name: &str,
    min: [f64; 3],
    max: [f64; 3],
    op: &str,
) -> Step {
    let mut params = json!({
        "length": round(max[0] - min[0]),
        "width": round(max[1] - min[1]),
        "height": round(max[2] - min[2]),
        "corner": min.map(round),
    });
    if creates {
        params["body_name"] = json!(name);
    } else {
        params["operation"] = json!(op);
    }
    Step {
        command: "solid.box",
        params,
        part,
        creates,
    }
}

pub fn cylinder_step(
    part: usize,
    base: [f64; 3],
    diameter: f64,
    height: f64,
    op: &str,
) -> Step {
    Step {
        command: "solid.cylinder",
        params: json!({
            "base": base.map(round),
            "diameter": round(diameter),
            "height": round(height),
            "operation": op,
        }),
        part,
        creates: false,
    }
}
