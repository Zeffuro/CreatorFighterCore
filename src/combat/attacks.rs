use super::{AttackPhase, HitLevel, Input, Move};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveFamily {
    Punch,
    Kick,
    Heavy,
    Special,
    Throw,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttackStance {
    Standing,
    Low,
    Air,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttackId {
    StandPunch,
    FollowPunch,
    LowPunch,
    ForwardPunch,
    AirPunch,
    StandKick,
    LowKick,
    ForwardKick,
    AirKick,
    Heavy,
    LowHeavy,
    AirHeavy,
    Solar,
    SolarClub,
    Throw,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AttackSpec {
    pub family: MoveFamily,
    pub stance: AttackStance,
    pub hit_level: HitLevel,
    pub startup: u16,
    pub active: u16,
    pub follow: u16,
    pub recovery: u16,
    pub damage: i32,
    pub hitstun: u16,
    pub blockstun: u16,
    pub hitstop_hit: u16,
    pub hitstop_block: u16,
    pub meter_cost: f32,
    pub pose_profile: &'static str,
}

impl AttackSpec {
    pub fn total(self) -> u16 {
        self.startup + self.active + self.follow + self.recovery
    }
    pub fn phase(self, tick: u16) -> AttackPhase {
        if tick <= self.startup {
            AttackPhase::Startup
        } else if tick <= self.startup + self.active {
            AttackPhase::Active
        } else if tick <= self.startup + self.active + self.follow {
            AttackPhase::FollowThrough
        } else {
            AttackPhase::Recovery
        }
    }
}

impl AttackId {
    pub fn from_move(kind: Move, level: HitLevel) -> Self {
        match (kind, level) {
            (Move::Light, HitLevel::Low) => Self::LowPunch,
            (Move::Light, HitLevel::Overhead) => Self::AirPunch,
            (Move::Light, _) => Self::StandPunch,
            (Move::Kick, HitLevel::Low) => Self::LowKick,
            (Move::Kick, HitLevel::Overhead) => Self::AirKick,
            (Move::Kick, _) => Self::StandKick,
            (Move::Heavy, HitLevel::Low) => Self::LowHeavy,
            (Move::Heavy, HitLevel::Overhead) => Self::AirHeavy,
            (Move::Heavy, _) => Self::Heavy,
            (Move::Solar, _) => Self::Solar,
            (Move::SolarClub, _) => Self::SolarClub,
            (Move::Throw, _) => Self::Throw,
        }
    }
    pub fn move_kind(self) -> Move {
        match self {
            Self::StandPunch
            | Self::FollowPunch
            | Self::LowPunch
            | Self::ForwardPunch
            | Self::AirPunch => Move::Light,
            Self::StandKick | Self::LowKick | Self::ForwardKick | Self::AirKick => Move::Kick,
            Self::Heavy | Self::LowHeavy | Self::AirHeavy => Move::Heavy,
            Self::Solar => Move::Solar,
            Self::SolarClub => Move::SolarClub,
            Self::Throw => Move::Throw,
        }
    }
    pub fn family(self) -> MoveFamily {
        match self.move_kind() {
            Move::Light => MoveFamily::Punch,
            Move::Kick => MoveFamily::Kick,
            Move::Heavy => MoveFamily::Heavy,
            Move::Solar | Move::SolarClub => MoveFamily::Special,
            Move::Throw => MoveFamily::Throw,
        }
    }
    pub fn resolve(kind: Move, input: Input, airborne: bool, facing: f32) -> Self {
        let input = input.normalized();
        let level = if airborne {
            HitLevel::Overhead
        } else if input.down {
            HitLevel::Low
        } else {
            HitLevel::Mid
        };
        let toward = if facing > 0.0 {
            input.right
        } else {
            input.left
        };
        match (kind, airborne, input.down, toward) {
            (Move::Light, false, false, true) => Self::ForwardPunch,
            (Move::Kick, false, false, true) => Self::ForwardKick,
            _ => Self::from_move(kind, level),
        }
    }
    pub fn spec(self) -> AttackSpec {
        let kind = self.move_kind();
        let stance = match self {
            Self::LowPunch | Self::LowKick | Self::LowHeavy => AttackStance::Low,
            Self::AirPunch | Self::AirKick | Self::AirHeavy => AttackStance::Air,
            _ => AttackStance::Standing,
        };
        let mut spec = AttackSpec {
            family: self.family(),
            stance,
            hit_level: match stance {
                AttackStance::Low => HitLevel::Low,
                AttackStance::Air => HitLevel::Overhead,
                _ => HitLevel::Mid,
            },
            startup: kind.startup(),
            active: kind.active(),
            follow: kind.follow_through(),
            recovery: kind.recovery(),
            damage: kind.damage(),
            hitstun: match kind {
                Move::Light => 15,
                Move::Heavy => 36,
                _ => 25,
            },
            blockstun: if kind == Move::Solar { 18 } else { 9 },
            hitstop_hit: kind.hitstop(false),
            hitstop_block: kind.hitstop(true),
            meter_cost: kind.meter_cost(),
            pose_profile: match self {
                Self::StandPunch => "stand_punch",
                Self::FollowPunch => "follow_punch",
                Self::LowPunch => "low_punch",
                Self::ForwardPunch => "forward_punch",
                Self::AirPunch => "air_punch",
                Self::StandKick => "kick",
                Self::LowKick => "low_kick",
                Self::ForwardKick => "forward_kick",
                Self::AirKick => "air_kick",
                Self::Heavy | Self::LowHeavy | Self::AirHeavy => "heavy_impact",
                Self::Solar => "solar_impact",
                Self::SolarClub => "solar_club_impact",
                Self::Throw => "throw_attacker",
            },
        };
        match self {
            Self::LowPunch => spec.startup = 6,
            Self::ForwardPunch => {
                spec.startup = 8;
                spec.follow = 4;
                spec.recovery = 16;
            }
            Self::ForwardKick => {
                spec.startup = 10;
                spec.follow = 5;
                spec.recovery = 18;
            }
            _ => {}
        }
        spec
    }
    pub fn can_cancel_into(self, next: Self) -> bool {
        if self == Self::StandPunch && next == Self::FollowPunch {
            return true;
        }
        if self.spec().stance == AttackStance::Air
            || next.spec().stance == AttackStance::Air
            || self.family() == next.family()
        {
            return false;
        }
        match self {
            Self::ForwardPunch | Self::ForwardKick => next.family() == MoveFamily::Heavy,
            Self::LowPunch => matches!(next.family(), MoveFamily::Kick | MoveFamily::Heavy),
            _ => self.move_kind().can_cancel_into(next.move_kind()),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ComboScaling {
    #[default]
    Baseline,
    ExtendedRounds,
}
impl ComboScaling {
    pub fn percent(self, hit: u16) -> i32 {
        let table = match self {
            Self::Baseline => [100, 90, 75, 60, 50, 40, 30],
            Self::ExtendedRounds => [100, 75, 55, 45, 35, 30, 25],
        };
        table[usize::from(hit.saturating_sub(1)).min(6)]
    }
    pub fn damage(self, raw: i32, hit: u16) -> i32 {
        (raw * self.percent(hit) / 100).max(1)
    }
}
