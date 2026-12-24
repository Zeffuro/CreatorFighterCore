mod parse;
#[cfg(test)]
mod tests;
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct StageCatalog {
    pub stages: Vec<StageTemplate>,
}
#[derive(Clone, Debug)]
pub struct StageTemplate {
    pub id: String,
    pub name_key: String,
    pub names: Value,
    pub max_pan: f32,
    pub smoothing: f32,
    pub layers: Vec<Layer>,
    pub controllers: Vec<Controller>,
}
#[derive(Clone, Debug)]
pub struct Layer {
    pub id: String,
    pub kind: String,
    pub foreground: bool,
    pub delta: f32,
    pub position: [f32; 2],
    pub size: [f32; 2],
    pub asset: Option<String>,
    pub frames: usize,
    pub frame_ticks: u32,
    pub params: Value,
}
#[derive(Clone, Debug)]
pub struct Controller {
    pub id: String,
    pub targets: Vec<String>,
    pub trigger: String,
    pub action: String,
    pub start_tick: f32,
    pub duration: f32,
    pub loop_ticks: f32,
    pub period: f32,
    pub amplitude: [f32; 2],
    pub velocity: [f32; 2],
    pub strength: f32,
}

impl Default for StageCatalog {
    fn default() -> Self {
        Self::from_json(include_str!("../../data/stages.json")).expect("Invalid built-in stages")
    }
}
impl Layer {
    pub fn number(&self, key: &str, fallback: f32) -> f32 {
        self.params[key].as_f64().map_or(fallback, |n| n as f32)
    }
    pub fn text(&self, key: &str) -> Option<&str> {
        self.params[key].as_str()
    }
    pub fn offset(&self, focus: f32) -> f32 {
        -focus * self.delta
    }
}
impl Controller {
    pub fn timeline(&self, tick: f32) -> Option<f32> {
        let elapsed = tick - self.start_tick;
        if elapsed < 0.0 {
            return None;
        }
        let local = if self.loop_ticks > 0.0 {
            elapsed % self.loop_ticks
        } else {
            elapsed
        };
        (self.duration == 0.0 || local < self.duration).then_some(local)
    }
}

pub fn safe_asset(path: &str) -> bool {
    path.ends_with(".png")
        && !path.contains(['\\', ':'])
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}
