#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputGlyph {
    Punch,
    Kick,
    Heavy,
    Solar,
    Club,
    #[allow(dead_code)]
    Throw,
    Low,
    Forward,
    #[allow(dead_code)]
    Jump,
    Follow,
}

#[derive(Clone, Copy, Debug)]
pub struct Route {
    pub title_key: &'static str,
    pub role_key: &'static str,
    pub steps: &'static [&'static [InputGlyph]],
    pub meter_cost: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteFamily {
    Confirm,
    Low,
    Punish,
    Space,
    Knockdown,
    MeterBridge,
    Reset,
}

impl RouteFamily {
    pub const ALL: [Self; 7] = [
        Self::Confirm,
        Self::Low,
        Self::Punish,
        Self::Space,
        Self::Knockdown,
        Self::MeterBridge,
        Self::Reset,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Confirm => "training.family.confirm",
            Self::Low => "training.family.low",
            Self::Punish => "training.family.punish",
            Self::Space => "training.family.space",
            Self::Knockdown => "training.family.knockdown",
            Self::MeterBridge => "training.family.meter_bridge",
            Self::Reset => "training.family.reset",
        }
    }

    pub fn recommended_route(self) -> usize {
        match self {
            Self::Confirm => 15,
            Self::Low => 6,
            Self::Punish => 3,
            Self::Space => 9,
            Self::Knockdown => 7,
            Self::MeterBridge => 2,
            Self::Reset => 12,
        }
    }
}

impl Route {
    pub fn attack_ids(&self) -> Vec<creator_fighter::AttackId> {
        use creator_fighter::AttackId;
        self.steps
            .iter()
            .map(|step| match *step {
                [Punch] => AttackId::StandPunch,
                [Follow, Punch] => AttackId::FollowPunch,
                [Low, Punch] => AttackId::LowPunch,
                [Forward, Punch] => AttackId::ForwardPunch,
                [Kick] => AttackId::StandKick,
                [Low, Kick] => AttackId::LowKick,
                [Forward, Kick] => AttackId::ForwardKick,
                [Heavy] => AttackId::Heavy,
                [Low, Heavy] => AttackId::LowHeavy,
                [Solar] => AttackId::Solar,
                [Club] => AttackId::SolarClub,
                _ => unreachable!("route contains an unsupported attack step"),
            })
            .collect()
    }

    pub fn family(&self) -> RouteFamily {
        match self.title_key {
            "training.route.07" | "training.route.09" => RouteFamily::Low,
            "training.route.04" | "training.route.05" | "training.route.11"
            | "training.route.12" | "training.route.15" => RouteFamily::Punish,
            "training.route.10" => RouteFamily::Space,
            "training.route.08" => RouteFamily::Knockdown,
            "training.route.01" | "training.route.02" | "training.route.03"
            | "training.route.17" => RouteFamily::MeterBridge,
            "training.route.13" | "training.route.14" => RouteFamily::Reset,
            _ => RouteFamily::Confirm,
        }
    }

    pub fn situational(&self) -> bool {
        matches!(self.title_key, "training.route.11" | "training.route.12")
    }

    pub fn is_reset(&self) -> bool {
        self.family() == RouteFamily::Reset
    }
}

use InputGlyph::*;

const P: &[InputGlyph] = &[Punch];
const FP: &[InputGlyph] = &[Follow, Punch];
const K: &[InputGlyph] = &[Kick];
const H: &[InputGlyph] = &[Heavy];
const S: &[InputGlyph] = &[Solar];
const C: &[InputGlyph] = &[Club];
const LP: &[InputGlyph] = &[Low, Punch];
const LK: &[InputGlyph] = &[Low, Kick];
const LH: &[InputGlyph] = &[Low, Heavy];
const FWP: &[InputGlyph] = &[Forward, Punch];
const FWK: &[InputGlyph] = &[Forward, Kick];

pub const ROUTES: &[Route] = &[
    Route {
        title_key: "training.route.01",
        role_key: "training.role.short",
        steps: &[P, FP, K],
        meter_cost: 0,
    },
    Route {
        title_key: "training.route.02",
        role_key: "training.role.follow_club",
        steps: &[P, FP, K, H, C],
        meter_cost: 80,
    },
    Route {
        title_key: "training.route.03",
        role_key: "training.role.follow_solar",
        steps: &[P, FP, K, H, S],
        meter_cost: 60,
    },
    Route {
        title_key: "training.route.04",
        role_key: "training.role.knockdown",
        steps: &[H, C],
        meter_cost: 80,
    },
    Route {
        title_key: "training.route.05",
        role_key: "training.role.space",
        steps: &[H, S],
        meter_cost: 60,
    },
    Route {
        title_key: "training.route.06",
        role_key: "training.role.short",
        steps: &[P, K],
        meter_cost: 0,
    },
    Route {
        title_key: "training.route.07",
        role_key: "training.role.low",
        steps: &[LP, LK],
        meter_cost: 0,
    },
    Route {
        title_key: "training.route.08",
        role_key: "training.role.knockdown",
        steps: &[P, K, H, C],
        meter_cost: 80,
    },
    Route {
        title_key: "training.route.09",
        role_key: "training.role.low_knockdown",
        steps: &[LP, LK, LH, C],
        meter_cost: 80,
    },
    Route {
        title_key: "training.route.10",
        role_key: "training.role.space",
        steps: &[P, K, H, S],
        meter_cost: 60,
    },
    Route {
        title_key: "training.route.11",
        role_key: "training.role.forward",
        steps: &[FWP, H, C],
        meter_cost: 80,
    },
    Route {
        title_key: "training.route.12",
        role_key: "training.role.forward",
        steps: &[FWK, H, C],
        meter_cost: 80,
    },
    Route {
        title_key: "training.route.13",
        role_key: "training.role.gap",
        steps: &[P, H, C],
        meter_cost: 80,
    },
    Route {
        title_key: "training.route.14",
        role_key: "training.role.gap_low",
        steps: &[LP, LH, C],
        meter_cost: 80,
    },
    Route {
        title_key: "training.route.15",
        role_key: "training.role.kick",
        steps: &[K, H, C],
        meter_cost: 80,
    },
    Route {
        title_key: "training.route.16",
        role_key: "training.role.save",
        steps: &[P, K, H],
        meter_cost: 0,
    },
    Route {
        title_key: "training.route.17",
        role_key: "training.role.follow_save",
        steps: &[P, FP, K, H],
        meter_cost: 0,
    },
];
