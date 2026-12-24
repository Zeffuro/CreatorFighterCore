mod basics;
mod coach;
mod rehearsal;
pub use basics::Basics;
mod dummy;
mod menu;
mod routes;
pub use menu::{Menu, MenuFocus, Panel, LESSON_ORDER};

pub use coach::{Coach, CoachInput, CoachReason, CoachStatus};
pub use rehearsal::{PracticePace, Rehearsal};
pub use routes::{InputGlyph, Route, RouteFamily, ROUTES};

pub const REFERENCE_ORDER: [usize; 17] = [5, 15, 6, 8, 3, 4, 10, 11, 14, 9, 7, 0, 16, 1, 2, 12, 13];
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DummyBehavior {
    #[default]
    AfterFirstHit,
    GuardAll,
    Stand,
    Crouch,
    Jump,
}

impl DummyBehavior {
    pub const ALL: [Self; 5] = [
        Self::AfterFirstHit,
        Self::GuardAll,
        Self::Stand,
        Self::Crouch,
        Self::Jump,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::AfterFirstHit => "training.dummy.after_hit",
            Self::GuardAll => "training.dummy.guard_all",
            Self::Stand => "training.dummy.stand",
            Self::Crouch => "training.dummy.crouch",
            Self::Jump => "training.dummy.jump",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DummySettings {
    pub behavior: DummyBehavior,
    pub invincible: bool,
}

impl Default for DummySettings {
    fn default() -> Self {
        Self {
            behavior: DummyBehavior::default(),
            invincible: true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Training {
    pub settings: DummySettings,
    pub selected_route: usize,
    pub panel: Option<Panel>,
    pub menu: Menu,
    pub lesson: usize,
    pub click_shortcuts: bool,
    pub needs_intro: bool,
    pub details: bool,
    pub basics: Option<Basics>,
    pub pace: PracticePace,
    pub rehearsal: Rehearsal,
    pub coach: Coach,
    contacted: bool,
}

impl Default for Training {
    fn default() -> Self {
        Self {
            settings: DummySettings::default(),
            selected_route: 5,
            panel: None,
            menu: Menu::default(),
            lesson: 0,
            click_shortcuts: true,
            needs_intro: true,
            details: false,
            basics: None,
            pace: PracticePace::default(),
            rehearsal: Rehearsal::default(),
            coach: Coach::default(),
            contacted: false,
        }
    }
}

impl Training {
    pub fn reset(&mut self) {
        self.contacted = false;
        self.panel = None;
        self.coach.reset();
        self.rehearsal = Rehearsal::default();
        if let Some(basics) = &mut self.basics {
            basics.reset_attempt();
        }
    }
}
