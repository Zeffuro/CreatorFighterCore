use creator_fighter::MatchRules;
use serde::{Deserialize, Serialize};

pub const PLAYABLE_FIGHTERS: &[&str] = &["striker", "powerhouse"];
pub const ROSTER: &[(&str, &str, &str)] = &[
    ("striker", "STRIKER", "fighter.striker"),
    ("powerhouse", "POWERHOUSE", "fighter.powerhouse"),
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlayerSettings {
    pub names: [String; 2],
    pub fighters: [String; 2],
    pub rules: MatchRules,
    pub language: String,
    pub stage: String,
    pub controller_prompts: String,
    pub night_preview: bool,
    pub reduced_motion: bool,
}

impl Default for PlayerSettings {
    fn default() -> Self {
        Self {
            names: Default::default(),
            fighters: ["striker".into(), "striker".into()],
            rules: MatchRules::default(),
            language: "nl".into(),
            stage: "arena-one".into(),
            controller_prompts: "auto".into(),
            night_preview: false,
            reduced_motion: false,
        }
    }
}

pub fn sanitize_name(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_ascii_graphic() || *c == ' ' || (c.is_alphanumeric() && *c <= 'ÿ'))
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(16)
        .collect::<String>()
        .trim()
        .to_owned()
}

impl PlayerSettings {
    pub fn character(&self, player: usize) -> creator_fighter::CharacterId {
        creator_fighter::CharacterId::from_id(&self.fighters[player])
            .unwrap_or(creator_fighter::CharacterId::Striker)
    }

    pub fn characters(&self) -> [creator_fighter::CharacterId; 2] {
        [self.character(0), self.character(1)]
    }
    pub fn normalized(mut self) -> Self {
        self.names = self.names.map(|name| sanitize_name(&name));
        for fighter in &mut self.fighters {
            if !PLAYABLE_FIGHTERS.contains(&fighter.as_str()) {
                *fighter = PLAYABLE_FIGHTERS[0].into();
            }
        }
        if self.rules.round_seconds == 99 {
            self.rules.round_seconds = 120;
        }
        self.rules = self.rules.normalized();
        self.language = match self.language.trim().to_ascii_lowercase().as_str() {
            "en" => "en".into(),
            _ => "nl".into(),
        };
        self.stage = self.stage.trim().to_ascii_lowercase();
        if !["auto", "xbox", "playstation", "generic"].contains(&self.controller_prompts.as_str()) {
            self.controller_prompts = "auto".into();
        }
        if self.stage == "retired-arena" {
            self.stage = "arena-one".into();
        }
        if self.stage.is_empty()
            || self.stage.len() > 48
            || !self
                .stage
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        {
            self.stage = "arena-one".into();
        }
        self
    }

    pub fn display_name(&self, player: usize) -> String {
        if self.names[player].is_empty() {
            format!("PLAYER {}", player + 1)
        } else {
            self.names[player].clone()
        }
    }

    pub fn character_name(&self, player: usize) -> &'static str {
        ROSTER
            .iter()
            .find(|entry| entry.0 == self.fighters[player])
            .map_or(ROSTER[0].1, |entry| entry.1)
    }

    pub fn load() -> Self {
        load_json()
            .as_deref()
            .and_then(decode)
            .unwrap_or_default()
            .normalized()
    }

    pub fn save(&self) -> Result<(), String> {
        save_json(&encode(self))
    }
}

fn decode(json: &str) -> Option<PlayerSettings> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    if !matches!(value["version"].as_u64(), Some(1 | 2)) {
        return None;
    }
    serde_json::from_value(value["settings"].clone()).ok()
}

fn encode(settings: &PlayerSettings) -> String {
    serde_json::json!({"version": 2, "settings": settings.clone().normalized()}).to_string()
}

#[cfg(not(target_arch = "wasm32"))]
#[path = "profile/storage.rs"]
pub mod storage;

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "env")]
extern "C" {
    fn cf_match_load(pointer: *mut u8, capacity: u32) -> u32;
    fn cf_match_save(pointer: *const u8, length: u32) -> u32;
}

fn load_json() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        let mut bytes = [0u8; 4096];
        let length = unsafe { cf_match_load(bytes.as_mut_ptr(), bytes.len() as u32) } as usize;
        (length > 0 && length <= bytes.len())
            .then(|| String::from_utf8(bytes[..length].to_vec()).ok())
            .flatten()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let path = storage::settings_path().ok()?;
        storage::load(&path, storage::legacy_path().as_deref())
    }
}

fn save_json(json: &str) -> Result<(), String> {
    #[cfg(target_arch = "wasm32")]
    {
        if unsafe { cf_match_save(json.as_ptr(), json.len() as u32) } == 1 {
            Ok(())
        } else {
            Err("Cannot save match settings".into())
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    storage::save(&storage::settings_path()?, json).map_err(|error| error.to_string())
}

#[cfg(test)]
#[path = "profile/tests.rs"]
mod tests;
