use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CharacterId {
    #[default]
    Faynominaal,
    Qucee,
}

impl CharacterId {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Faynominaal => "faynominaal",
            Self::Qucee => "qucee",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "faynominaal" => Some(Self::Faynominaal),
            "qucee" => Some(Self::Qucee),
            _ => None,
        }
    }
}
