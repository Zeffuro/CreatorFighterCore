use super::*;
use std::collections::BTreeSet;

fn number(v: &Value, key: &str, default: f32, min: f32, max: f32) -> Result<f32, String> {
    let n = match v.get(key) {
        Some(value) => value
            .as_f64()
            .ok_or_else(|| format!("Expected number: {key}"))? as f32,
        None => default,
    };
    if n.is_finite() && (min..=max).contains(&n) {
        Ok(n)
    } else {
        Err(format!("Out of range: {key}"))
    }
}
fn string(v: &Value, key: &str) -> Result<String, String> {
    v[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| format!("Missing {key}"))
}
fn pair(v: &Value, key: &str, default: [f32; 2]) -> Result<[f32; 2], String> {
    let Some(value) = v.get(key) else {
        return Ok(default);
    };
    let values = value
        .as_array()
        .filter(|a| a.len() == 2)
        .ok_or_else(|| format!("Expected pair: {key}"))?;
    let mut result = [0.0; 2];
    for i in 0..2 {
        result[i] = values[i]
            .as_f64()
            .ok_or_else(|| format!("Expected number in {key}"))? as f32;
        if !result[i].is_finite() || result[i].abs() > 8192.0 {
            return Err(format!("Invalid {key}"));
        }
    }
    Ok(result)
}
fn array<'a>(v: &'a Value, key: &str) -> Result<&'a Vec<Value>, String> {
    v[key]
        .as_array()
        .ok_or_else(|| format!("Missing array: {key}"))
}

impl StageCatalog {
    pub fn from_json(source: &str) -> Result<Self, String> {
        let root: Value = serde_json::from_str(source).map_err(|e| e.to_string())?;
        if root["schema_version"] != 1 {
            return Err("Unsupported stage schema".into());
        }
        let stages = array(&root, "stages")?;
        if stages.is_empty() || stages.len() > 32 {
            return Err("Expected 1–32 stages".into());
        }
        let mut ids = BTreeSet::new();
        let mut result = Vec::new();
        for v in stages {
            let id = string(v, "id")?;
            if !ids.insert(id.clone()) {
                return Err(format!("Duplicate stage {id}"));
            }
            if v.get("ground_y").is_some_and(|y| y.as_f64() != Some(296.0)) {
                return Err("Ground must match fighter root at 296".into());
            }
            let mut layer_ids = BTreeSet::new();
            let mut layers = Vec::new();
            let source_layers = array(v, "layers")?;
            if source_layers.is_empty() || source_layers.len() > 64 {
                return Err("Expected 1–64 layers".into());
            }
            for l in source_layers {
                let id = string(l, "id")?;
                if !layer_ids.insert(id.clone()) {
                    return Err(format!("Duplicate layer {id}"));
                }
                let kind = string(l, "kind")?;
                if ![
                    "sky",
                    "floodlights",
                    "image",
                    "crowd",
                    "flags",
                    "pitch",
                    "railing",
                    "cave",
                    "street-life",
                    "bridge-roof",
                    "bridge-roadway",
                    "river-life",
                ]
                .contains(&kind.as_str())
                {
                    return Err(format!("Unknown layer kind {kind}"));
                }
                let asset = l["asset"].as_str().map(str::to_owned);
                if asset.as_ref().is_some_and(|p| !safe_asset(p))
                    || (kind == "image" && asset.is_none())
                {
                    return Err(format!("Invalid image path in {id}"));
                }
                let size = pair(l, "size", [960.0, 360.0])?;
                if size.iter().any(|n| *n <= 0.0) {
                    return Err("Layer size must be positive".into());
                }
                layers.push(Layer {
                    id,
                    kind,
                    foreground: l["plane"].as_str() == Some("front"),
                    delta: number(l, "delta", 1.0, 0.0, 2.0)?,
                    position: pair(l, "position", [-160.0, 0.0])?,
                    size,
                    asset,
                    frames: number(l, "frames", 1.0, 1.0, 64.0)? as usize,
                    frame_ticks: number(l, "frame_ticks", 8.0, 1.0, 3600.0)? as u32,
                    params: l.get("params").cloned().unwrap_or(Value::Null),
                });
            }
            let mut controllers = Vec::new();
            for layer in &layers {
                if layer
                    .text("mask_layer")
                    .is_some_and(|mask| !layer_ids.contains(mask))
                {
                    return Err(format!("Unknown crowd mask in {}", layer.id));
                }
            }
            let mut controller_ids = BTreeSet::new();
            for c in array(v, "controllers")? {
                if controllers.len() >= 128 {
                    return Err("Too many stage controllers".into());
                }
                let id = string(c, "id")?;
                if !controller_ids.insert(id.clone()) {
                    return Err(format!("Duplicate controller {id}"));
                }
                let targets: Vec<String> = array(c, "targets")?
                    .iter()
                    .map(|t| t.as_str().unwrap_or("").to_owned())
                    .collect();
                if targets.is_empty() || targets.iter().any(|t| !layer_ids.contains(t)) {
                    return Err(format!("Unknown target in {id}"));
                }
                let trigger = string(c, "trigger")?;
                let action = string(c, "action")?;
                if !["always", "hit", "round_end"].contains(&trigger.as_str())
                    || !["sine", "velocity", "cheer"].contains(&action.as_str())
                {
                    return Err(format!("Invalid controller {id}"));
                }
                controllers.push(Controller {
                    id,
                    targets,
                    trigger,
                    action,
                    start_tick: number(c, "start_tick", 0.0, 0.0, 36000.0)?,
                    duration: number(c, "duration_ticks", 0.0, 0.0, 36000.0)?,
                    loop_ticks: number(c, "loop_ticks", 0.0, 0.0, 36000.0)?,
                    period: number(c, "period_ticks", 180.0, 1.0, 36000.0)?,
                    amplitude: pair(c, "amplitude", [0.0; 2])?,
                    velocity: pair(c, "velocity", [0.0; 2])?,
                    strength: number(c, "strength", 1.0, 0.0, 4.0)?,
                });
            }
            result.push(StageTemplate {
                id,
                name_key: v["name_key"].as_str().unwrap_or("").into(),
                names: v["names"].clone(),
                max_pan: number(&v["camera"], "max_pan", 48.0, 0.0, 120.0)?,
                smoothing: number(&v["camera"], "smoothing", 5.0, 0.1, 20.0)?,
                layers,
                controllers,
            });
        }
        Ok(Self { stages: result })
    }
}
