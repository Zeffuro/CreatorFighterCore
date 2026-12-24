use serde::{Deserialize, Serialize};

use super::TICK_RATE;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MatchRules {
    pub round_seconds: u16,
    pub wins_required: u8,
}

impl Default for MatchRules {
    fn default() -> Self {
        Self {
            round_seconds: 60,
            wins_required: 2,
        }
    }
}

impl MatchRules {
    pub fn validate(self) -> Result<(), String> {
        if !matches!(self.round_seconds, 0 | 30 | 60 | 120) {
            return Err("round time must be unlimited, 30, 60 or 120 seconds".into());
        }
        if !matches!(self.wins_required, 1..=3) {
            return Err("wins required must be 1, 2 or 3".into());
        }
        Ok(())
    }

    pub fn normalized(self) -> Self {
        Self {
            round_seconds: if matches!(self.round_seconds, 0 | 30 | 60 | 120) {
                self.round_seconds
            } else {
                Self::default().round_seconds
            },
            wins_required: if matches!(self.wins_required, 1..=3) {
                self.wins_required
            } else {
                Self::default().wins_required
            },
        }
    }

    pub fn timer_ticks(self) -> u32 {
        u32::from(self.round_seconds) * TICK_RATE
    }
}
