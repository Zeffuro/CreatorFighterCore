pub const TICK_RATE: u32 = 60;
pub const MAX_HP: i32 = 1000;
pub const MAX_METER: f32 = 100.0;
pub const FUTURE_SUPER_METER_COST: f32 = MAX_METER;
pub const ARENA_LEFT: f32 = 56.0;
pub const ARENA_RIGHT: f32 = 968.0;
pub const COMBO_DISPLAY_TICKS: u16 = 90;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Combo {
    pub hits: u16,
    pub damage: i32,
    pub active: bool,
    pub display_ticks: u16,
    pub last_attack: Option<super::AttackId>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Input {
    pub left: bool,
    pub right: bool,
    pub down: bool,
    pub guard: bool,
    pub jump: bool,
    pub light: bool,
    pub heavy: bool,
    pub special: bool,
    pub kick: bool,
    pub special2: bool,
    pub taunt: bool,
    pub throw: bool,
}

impl Input {
    pub fn normalized(mut self) -> Self {
        if self.left && self.right {
            self.left = false;
            self.right = false;
        }
        self
    }
    pub fn with_throw_chord(mut self) -> Self {
        if self.light && self.kick {
            self.throw = true;
            self.light = false;
            self.kick = false;
        }
        self
    }
    pub fn clear_edges(&mut self) {
        self.jump = false;
        self.light = false;
        self.heavy = false;
        self.special = false;
        self.kick = false;
        self.special2 = false;
        self.taunt = false;
        self.throw = false;
    }
    pub fn merge(&mut self, next: Self) {
        self.left = next.left;
        self.right = next.right;
        self.down = next.down;
        self.guard = next.guard;
        self.jump |= next.jump;
        self.light |= next.light;
        self.heavy |= next.heavy;
        self.special |= next.special;
        self.kick |= next.kick;
        self.special2 |= next.special2;
        self.taunt |= next.taunt;
        self.throw |= next.throw;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Light,
    Heavy,
    Solar,
    Kick,
    SolarClub,
    Throw,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttackPhase {
    Startup,
    Active,
    FollowThrough,
    Recovery,
}

impl Move {
    pub fn meter_cost(self) -> f32 {
        match self {
            Self::Solar => 60.0,
            Self::SolarClub => 80.0,
            _ => 0.0,
        }
    }
    pub fn hitstop(self, blocked: bool) -> u16 {
        if blocked {
            return match self {
                Self::Light | Self::Kick => 2,
                Self::Throw => 0,
                Self::Heavy | Self::Solar | Self::SolarClub => 3,
            };
        }
        match self {
            Self::Light => 4,
            Self::Throw => 0,
            Self::Kick => 6,
            Self::Heavy => 11,
            Self::Solar => 9,
            Self::SolarClub => 14,
        }
    }
    pub fn can_cancel_into(self, next: Self) -> bool {
        matches!(
            (self, next),
            (
                Self::Light,
                Self::Kick | Self::Heavy | Self::Solar | Self::SolarClub
            ) | (Self::Kick, Self::Heavy | Self::Solar | Self::SolarClub)
                | (Self::Heavy, Self::Solar | Self::SolarClub)
        )
    }
    pub fn startup(self) -> u16 {
        match self {
            Self::Light => 5,
            Self::Throw => 5,
            Self::Heavy => 14,
            Self::Kick => 7,
            Self::Solar => 20,
            Self::SolarClub => 18,
        }
    }
    pub fn active(self) -> u16 {
        match self {
            Self::Light | Self::Kick => 3,
            Self::Throw => 2,
            Self::Heavy => 4,
            Self::Solar => 1,
            Self::SolarClub => 4,
        }
    }
    pub fn total(self) -> u16 {
        match self {
            Self::Light => 28,
            Self::Throw => 34,
            Self::Heavy => 50,
            Self::Solar => 65,
            Self::Kick => 30,
            Self::SolarClub => 64,
        }
    }
    pub fn recovery(self) -> u16 {
        self.total() - self.startup() - self.active() - self.follow_through()
    }
    pub fn follow_through(self) -> u16 {
        match self {
            Self::Throw => 0,
            Self::Light => 3,
            Self::Kick => 4,
            Self::Heavy => 8,
            Self::Solar => 8,
            Self::SolarClub => 10,
        }
    }
    pub fn phase(self, tick: u16) -> AttackPhase {
        if tick <= self.startup() {
            AttackPhase::Startup
        } else if tick <= self.startup() + self.active() {
            AttackPhase::Active
        } else if tick <= self.startup() + self.active() + self.follow_through() {
            AttackPhase::FollowThrough
        } else {
            AttackPhase::Recovery
        }
    }
    pub fn cancel_window(self) -> u16 {
        match self {
            Self::Light => 8,
            Self::Kick | Self::Heavy => 10,
            _ => 0,
        }
    }
    pub fn damage(self) -> i32 {
        match self {
            Self::Light => 45,
            Self::Throw => 120,
            Self::Heavy => 135,
            Self::Solar => 180,
            Self::Kick => 90,
            Self::SolarClub => 220,
        }
    }
    pub fn combo_damage(self, hit: u16) -> i32 {
        super::ComboScaling::Baseline.damage(self.damage(), hit)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitLevel {
    Mid,
    Low,
    Overhead,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Attack {
    pub id: super::AttackId,
    pub kind: Move,
    pub tick: u16,
    pub connected: bool,
    pub confirmed_at: Option<u16>,
    pub level: HitLevel,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Box2 {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Box2 {
    pub fn overlaps(self, other: Self) -> bool {
        self.x < other.x + other.w
            && self.x + self.w > other.x
            && self.y < other.y + other.h
            && self.y + self.h > other.y
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Projectile {
    pub owner: usize,
    pub x: f32,
    pub y: f32,
    pub direction: f32,
    pub life: u16,
}

impl Projectile {
    pub(super) const SPAWN_OFFSET: f32 = 76.0;
    pub(super) const HEIGHT: f32 = 114.0;
    pub(super) const SPEED: f32 = 5.4;
    pub(super) const POWERHOUSE_LIFE: u16 = 36;

    pub(super) fn hitbox(&self) -> Box2 {
        Box2 {
            x: self.x - 18.0,
            y: self.y - 16.0,
            w: 36.0,
            h: 32.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Intro(u16),
    Fighting,
    RoundEnd { ticks: u16, winner: Option<usize> },
    MatchEnd { winner: usize },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    AttackStarted {
        player: usize,
        id: super::AttackId,
    },
    Taunt {
        player: usize,
    },
    Swing(Move),
    Shot,
    DumbbellThrown {
        player: usize,
    },
    Hit {
        attacker: usize,
        attack_id: super::AttackId,
        damage: i32,
        combo_hit: u16,
        x: f32,
        y: f32,
        blocked: bool,
        kind: Move,
        direction: f32,
    },
    Knockout {
        match_end: bool,
    },
    ThrowCapture {
        attacker: usize,
        direction: f32,
    },
    ThrowTech {
        x: f32,
        direction: f32,
    },
    ThrowRelease {
        attacker: usize,
        x: f32,
        y: f32,
        direction: f32,
    },
    RoundOver,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThrowPose {
    Attacker(u16),
    Victim(u16),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grapple {
    pub attacker: usize,
    pub direction: f32,
    pub anchor: f32,
    pub age: u16,
}

impl Attack {
    pub fn new(kind: Move, level: HitLevel, tick: u16) -> Self {
        Self {
            id: super::AttackId::from_move(kind, level),
            kind,
            level,
            tick,
            connected: false,
            confirmed_at: None,
        }
    }
    pub fn spec(self) -> super::AttackSpec {
        self.id.spec()
    }
}
