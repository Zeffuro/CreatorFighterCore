use creator_fighter::{AttackId, AttackStance, Input, Match, Move};

use super::{CoachStatus, Training, ROUTES};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PracticePace {
    #[default]
    StepByStep,
    RealTime,
}

impl PracticePace {
    pub fn key(self) -> &'static str {
        match self {
            Self::StepByStep => "training.pace.step_by_step",
            Self::RealTime => "training.pace.real_time",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Rehearsal {
    pub waiting: bool,
    pub wrong_button: bool,
    matched: usize,
}

impl Training {
    pub fn result_action(&self) -> Option<bool> {
        if self.basics.is_some() {
            return None;
        }
        match self.coach.status {
            CoachStatus::Failed => Some(false),
            CoachStatus::CompletedTrue | CoachStatus::Reset => {
                Some(self.pace == PracticePace::StepByStep)
            }
            _ => None,
        }
    }

    pub fn observe_rehearsal(&mut self) {
        let matched = self.coach.matched;
        self.rehearsal.waiting = self.basics.is_none()
            && self.pace == PracticePace::StepByStep
            && self.coach.status == CoachStatus::InProgress
            && matched > self.rehearsal.matched;
        self.rehearsal.matched = matched;
    }

    pub fn hold_rehearsal(&mut self, game: &Match, input: Input) -> bool {
        if self.basics.is_some() || self.pace != PracticePace::StepByStep || !self.rehearsal.waiting
        {
            return false;
        }
        let expected = ROUTES[self.selected_route].attack_ids()[self.coach.matched];
        let input = input.normalized().with_throw_chord();
        if matches_button(input, expected, game.fighters[0].facing) {
            self.rehearsal.waiting = false;
            self.rehearsal.wrong_button = false;
            return false;
        }
        self.rehearsal.wrong_button |= pressed(input).is_some();
        true
    }
}

fn pressed(input: Input) -> Option<Move> {
    if input.throw {
        Some(Move::Throw)
    } else if input.special2 {
        Some(Move::SolarClub)
    } else if input.special {
        Some(Move::Solar)
    } else if input.kick {
        Some(Move::Kick)
    } else if input.heavy {
        Some(Move::Heavy)
    } else if input.light {
        Some(Move::Light)
    } else {
        None
    }
}

fn matches_button(input: Input, id: AttackId, facing: f32) -> bool {
    if input.guard || pressed(input) != Some(id.move_kind()) {
        return false;
    }
    let toward = if facing < 0.0 {
        input.left
    } else {
        input.right
    };
    if matches!(id, AttackId::ForwardPunch | AttackId::ForwardKick) {
        toward && !input.down
    } else if id.spec().stance == AttackStance::Low {
        input.down
    } else if matches!(id.move_kind(), Move::Light | Move::Kick) {
        !input.down && !toward
    } else if id.move_kind() == Move::Heavy {
        !input.down
    } else {
        true
    }
}

#[cfg(test)]
#[path = "rehearsal_tests.rs"]
mod tests;
