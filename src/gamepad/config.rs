use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PadButton {
    West,
    South,
    North,
    East,
    RightShoulder,
    LeftShoulder,
    RightTrigger,
    LeftTrigger,
}

impl PadButton {
    pub const ALL: [Self; 8] = [
        Self::West,
        Self::South,
        Self::North,
        Self::East,
        Self::RightShoulder,
        Self::LeftShoulder,
        Self::RightTrigger,
        Self::LeftTrigger,
    ];
    pub fn mask(self) -> u32 {
        match self {
            Self::West => super::LIGHT,
            Self::South => super::SOUTH,
            Self::North => super::HEAVY,
            Self::East => super::SOLAR,
            Self::RightShoulder => super::SOLAR_CLUB,
            Self::LeftShoulder => super::TAUNT,
            Self::RightTrigger => super::GUARD,
            Self::LeftTrigger => super::THROW,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlPreset {
    Default,
    Shoulders,
    Fightstick,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum ControlAction {
    Light,
    Kick,
    Heavy,
    Special,
    Special2,
    Taunt,
    Guard,
    Throw,
}
impl ControlAction {
    pub const ALL: [Self; 8] = [
        Self::Light,
        Self::Kick,
        Self::Heavy,
        Self::Special,
        Self::Special2,
        Self::Taunt,
        Self::Guard,
        Self::Throw,
    ];
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ControlsSettings {
    pub bindings: [PadButton; 8],
    pub rumble: u8,
}

impl Default for ControlsSettings {
    fn default() -> Self {
        Self {
            bindings: PadButton::ALL,
            rumble: 65,
        }
    }
}

impl ControlsSettings {
    pub fn normalized(mut self) -> Self {
        self.rumble = self.rumble.min(100);
        let mut used = Vec::new();
        for binding in &mut self.bindings {
            if used.contains(binding) {
                *binding = *PadButton::ALL
                    .iter()
                    .find(|button| !used.contains(button))
                    .unwrap();
            }
            used.push(*binding);
        }
        self
    }
    pub fn preset(&mut self, preset: ControlPreset) {
        use PadButton::*;
        self.bindings = match preset {
            ControlPreset::Default => PadButton::ALL,
            ControlPreset::Shoulders => [
                West,
                South,
                RightShoulder,
                East,
                North,
                LeftTrigger,
                RightTrigger,
                LeftShoulder,
            ],
            ControlPreset::Fightstick => [
                West,
                North,
                RightShoulder,
                South,
                East,
                LeftTrigger,
                RightTrigger,
                LeftShoulder,
            ],
        };
    }
    pub fn set_binding(&mut self, action: usize, button: PadButton) {
        if action >= self.bindings.len() {
            return;
        }
        if let Some(other) = self
            .bindings
            .iter()
            .position(|candidate| *candidate == button)
        {
            self.bindings.swap(action, other);
        } else {
            self.bindings[action] = button;
        }
    }
    pub(super) fn map(&self, raw: u32) -> u32 {
        const ACTIONS: [u32; 8] = [
            super::LIGHT,
            super::KICK,
            super::HEAVY,
            super::SOLAR,
            super::SOLAR_CLUB,
            super::TAUNT,
            super::GUARD,
            super::THROW,
        ];
        let mut mapped = raw & (super::LEFT | super::RIGHT | super::UP | super::DOWN);
        for (button, action) in self.bindings.iter().zip(ACTIONS) {
            if raw & button.mask() != 0 {
                mapped |= action;
            }
        }
        mapped
    }
    pub fn load() -> Self {
        load_json()
            .as_deref()
            .and_then(decode)
            .unwrap_or_default()
            .normalized()
    }
    pub fn save(&self) -> Result<(), String> {
        let json =
            serde_json::json!({"version": 1, "settings": self.clone().normalized()}).to_string();
        save_json(&json)
    }
}

fn decode(json: &str) -> Option<ControlsSettings> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    if value["version"].as_u64() != Some(1) {
        return None;
    }
    serde_json::from_value(value["settings"].clone()).ok()
}

#[cfg(not(target_arch = "wasm32"))]
use crate::profile::storage;

#[cfg(not(target_arch = "wasm32"))]
fn path() -> Result<std::path::PathBuf, String> {
    if let Some(path) =
        std::env::var_os("CREATOR_FIGHTER_CORE_CONTROLS_PATH").filter(|v| !v.is_empty())
    {
        return Ok(path.into());
    }
    storage::settings_path().map(|path| path.with_file_name("controls.json"))
}

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "env")]
extern "C" {
    fn cf_controls_load(pointer: *mut u8, capacity: u32) -> u32;
    fn cf_controls_save(pointer: *const u8, length: u32) -> u32;
}

fn load_json() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        let mut bytes = [0; 4096];
        let length = unsafe { cf_controls_load(bytes.as_mut_ptr(), bytes.len() as u32) } as usize;
        (length > 0 && length <= bytes.len())
            .then(|| String::from_utf8(bytes[..length].to_vec()).ok())
            .flatten()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        storage::load(&path().ok()?, None)
    }
}

fn save_json(json: &str) -> Result<(), String> {
    #[cfg(target_arch = "wasm32")]
    {
        if unsafe { cf_controls_save(json.as_ptr(), json.len() as u32) } == 1 {
            Ok(())
        } else {
            Err("Cannot save controls".into())
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        storage::save(&path()?, json).map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presets_and_conflict_swap_keep_all_actions_reachable() {
        for preset in [
            ControlPreset::Default,
            ControlPreset::Shoulders,
            ControlPreset::Fightstick,
        ] {
            let mut settings = ControlsSettings::default();
            settings.preset(preset);
            for button in PadButton::ALL {
                assert!(settings.bindings.contains(&button));
            }
            let previous = settings.bindings[0];
            let other = settings.bindings[4];
            settings.set_binding(0, other);
            assert_eq!(settings.bindings[0], other);
            assert_eq!(settings.bindings[4], previous);
        }
    }
    #[test]
    fn corrupt_duplicate_settings_normalize_and_unknown_versions_reset() {
        let settings = ControlsSettings {
            bindings: [PadButton::West; 8],
            rumble: 255,
        }
        .normalized();
        assert_eq!(
            settings,
            ControlsSettings {
                rumble: 100,
                ..ControlsSettings::default()
            }
        );
        assert!(decode(r#"{"version":2,"settings":{}}"#).is_none());
        assert!(decode("invalid").is_none());
        assert_eq!(
            decode(r#"{"version":1,"settings":{}}"#),
            Some(ControlsSettings::default())
        );
    }
}
