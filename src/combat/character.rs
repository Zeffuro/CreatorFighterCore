use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CharacterId {
    #[default]
    Striker,
    Powerhouse,
}

impl CharacterId {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Striker => "striker",
            Self::Powerhouse => "powerhouse",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "striker" => Some(Self::Striker),
            "powerhouse" => Some(Self::Powerhouse),
            _ => None,
        }
    }
}
