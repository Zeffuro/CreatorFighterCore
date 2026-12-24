use std::collections::VecDeque;

use creator_fighter::combat::telemetry::independently_actionable;
use creator_fighter::{AttackId, CharacterId, Event, Input, Match, Move, Phase};

use super::routes::ROUTES;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CoachStatus {
    #[default]
    Ready,
    InProgress,
    CompletedTrue,
    Reset,
    Failed,
}

impl CoachStatus {
    pub fn key(self) -> &'static str {
        match self {
            Self::Ready => "training.coach.ready",
            Self::InProgress => "training.coach.progress",
            Self::CompletedTrue => "training.coach.completed",
            Self::Reset => "training.coach.reset",
            Self::Failed => "training.coach.failed",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoachReason {
    WrongMove,
    Whiff,
    Blocked,
    Gap,
    MissingFollow,
    MissingConfirm,
    InsufficientMeter,
    EquipmentUnavailable,
    Interrupted,
}

impl CoachReason {
    pub fn key(self) -> &'static str {
        match self {
            Self::WrongMove => "training.coach.wrong_move",
            Self::Whiff => "training.coach.whiff",
            Self::Blocked => "training.coach.blocked",
            Self::Gap => "training.coach.gap",
            Self::MissingFollow => "training.coach.missing_follow",
            Self::MissingConfirm => "training.coach.missing_confirm",
            Self::InsufficientMeter => "training.coach.meter",
            Self::EquipmentUnavailable => "training.coach.equipment",
            Self::Interrupted => "training.coach.interrupted",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CoachInput {
    pub tick: u64,
    pub input: Input,
    pub started: Option<AttackId>,
}

#[derive(Clone, Copy, Debug)]
struct PendingInput {
    kind: Move,
    remaining: u8,
    valid: bool,
    equipment: bool,
    meter: bool,
}

#[derive(Clone, Copy, Debug)]
struct Started {
    id: AttackId,
    contacted: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Coach {
    pub status: CoachStatus,
    pub reason: Option<CoachReason>,
    pub matched: usize,
    pub damage: i32,
    pub history: VecDeque<CoachInput>,
    selected: Option<usize>,
    last_tick: Option<u64>,
    round: Option<u16>,
    armed: bool,
    continuous: bool,
    pending: Option<PendingInput>,
    attack: Option<Started>,
}

impl Coach {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn observe(&mut self, before: &Match, after: &Match, input: Input, route: usize) {
        if self.selected == Some(route)
            && self.round == Some(before.round)
            && self.last_tick.is_some_and(|tick| after.tick <= tick)
        {
            return;
        }
        if self.selected != Some(route)
            || self.round != Some(before.round)
            || self.last_tick.is_some_and(|tick| tick != before.tick)
        {
            self.reset();
            self.selected = Some(route);
            self.round = Some(before.round);
        }
        if after.tick != before.tick + 1 || before.phase != Phase::Fighting {
            return;
        }
        self.last_tick = Some(after.tick);
        let Some(route) = ROUTES.get(route) else {
            return;
        };
        let ids = route.attack_ids();
        let input = input.normalized().with_throw_chord();
        if let Some(kind) = pressed(input) {
            self.push(CoachInput {
                tick: after.tick,
                input,
                started: None,
            });
            self.pending = Some(PendingInput {
                kind,
                remaining: 6,
                valid: !input.guard,
                equipment: false,
                meter: false,
            });
        }

        if self.armed
            && self.matched > 0
            && self.matched < ids.len()
            && self.continuous
            && recovery_window(before)
        {
            self.continuous = false;
            let reason = if ids[self.matched] == AttackId::FollowPunch {
                CoachReason::MissingFollow
            } else {
                CoachReason::Gap
            };
            self.fail(reason, route.is_reset());
        }

        for event in &after.events {
            match *event {
                Event::AttackStarted { player: 0, id } => {
                    self.push(CoachInput {
                        tick: after.tick,
                        input,
                        started: Some(id),
                    });
                    let fresh = self
                        .pending
                        .is_some_and(|pending| pending.kind == id.move_kind());
                    self.pending = None;
                    if !self.armed && !fresh {
                        continue;
                    }
                    if id == ids[0] && (self.status != CoachStatus::InProgress || self.matched == 0)
                    {
                        self.matched = 0;
                        self.damage = 0;
                        self.reason = None;
                        self.status = CoachStatus::InProgress;
                        self.armed = true;
                        self.continuous = true;
                    } else if !self.armed || ids.get(self.matched) != Some(&id) {
                        self.fail(CoachReason::WrongMove, false);
                    }
                    self.attack = Some(Started {
                        id,
                        contacted: false,
                    });
                }
                Event::Hit {
                    attacker: 0,
                    attack_id,
                    blocked,
                    combo_hit,
                    damage,
                    ..
                } => {
                    let observed = self
                        .attack
                        .is_some_and(|attack| attack.id == attack_id && !attack.contacted);
                    if let Some(attack) = &mut self.attack {
                        if attack.id == attack_id {
                            attack.contacted = true;
                        }
                    }
                    if !self.armed {
                        continue;
                    }
                    if !observed {
                        self.fail(CoachReason::WrongMove, false);
                    } else if blocked {
                        self.fail(CoachReason::Blocked, route.is_reset());
                    } else if ids.get(self.matched) != Some(&attack_id) {
                        self.fail(CoachReason::WrongMove, false);
                    } else if self.status == CoachStatus::InProgress
                        || self.status == CoachStatus::Reset
                        || (self.continuous
                            && matches!(
                                self.reason,
                                Some(
                                    CoachReason::MissingConfirm
                                        | CoachReason::InsufficientMeter
                                        | CoachReason::EquipmentUnavailable
                                )
                            ))
                    {
                        if self.status == CoachStatus::Failed {
                            self.reason = None;
                            self.status = CoachStatus::InProgress;
                        }
                        if self.matched > 0 && combo_hit <= 1 {
                            self.continuous = false;
                            self.fail(CoachReason::Gap, route.is_reset());
                        }
                        self.matched += 1;
                        self.damage += damage;
                        if self.matched == ids.len() {
                            self.status = if route.is_reset() {
                                CoachStatus::Reset
                            } else if self.continuous {
                                CoachStatus::CompletedTrue
                            } else {
                                CoachStatus::Failed
                            };
                        }
                    }
                }
                Event::Hit { attacker: 1, .. } | Event::ThrowCapture { attacker: 1, .. }
                    if self.armed || self.pending.is_some() =>
                {
                    self.fail(CoachReason::Interrupted, false);
                    self.pending = None;
                }
                _ => {}
            }
        }

        if let Some(attack) = self.attack {
            let active = after.fighters[0].attack.is_some_and(|a| a.id == attack.id);
            let projectile =
                attack.id == AttackId::Solar && after.projectiles.iter().any(|p| p.owner == 0);
            if !active && !projectile {
                self.attack = None;
                if !attack.contacted && self.reason != Some(CoachReason::Interrupted) {
                    self.fail(CoachReason::Whiff, false);
                }
            }
        }
        // Buffers age in simulation ticks, and freeze throughout hitstop.
        if before.hitstop == 0 && before.grapple.is_none() {
            if let Some(mut pending) = self.pending.take() {
                let fighter = &before.fighters[0];
                pending.valid &= !input.guard;
                let ready = pending.valid
                    && fighter.stun == 0
                    && fighter.taunt == 0
                    && fighter.knockdown == 0
                    && fighter.throw_pose.is_none()
                    && fighter.y == 0.0
                    && after.fighters[0].y == 0.0;
                pending.equipment |= ready
                    && fighter.character == CharacterId::Powerhouse
                    && pending.kind == Move::Solar
                    && fighter.dumbbell_out;
                pending.meter |=
                    ready && fighter.attack.is_none() && fighter.energy < pending.kind.meter_cost();
                pending.remaining = pending.remaining.saturating_sub(1);
                if pending.remaining > 0 {
                    self.pending = Some(pending);
                } else {
                    let reason = if pending.equipment {
                        CoachReason::EquipmentUnavailable
                    } else if pending.meter && after.fighters[0].energy < pending.kind.meter_cost()
                    {
                        CoachReason::InsufficientMeter
                    } else {
                        CoachReason::MissingConfirm
                    };
                    self.fail(reason, false);
                }
            }
        }
    }

    fn push(&mut self, entry: CoachInput) {
        if self.history.len() == 8 {
            self.history.pop_front();
        }
        self.history.push_back(entry);
    }

    fn fail(&mut self, reason: CoachReason, reset: bool) {
        if self.status == CoachStatus::CompletedTrue {
            return;
        }
        if self.reason.is_none()
            || matches!(reason, CoachReason::Blocked | CoachReason::Interrupted)
        {
            self.reason = Some(reason);
        }
        self.status = if reset {
            CoachStatus::Reset
        } else {
            CoachStatus::Failed
        };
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

fn recovery_window(game: &Match) -> bool {
    let f = &game.fighters[1];
    independently_actionable(game, 1)
        || (game.hitstop == 0
            && f.hp > 0
            && f.y == 0.0
            && f.stun == 1
            && f.knockdown <= 1
            && f.attack.is_none()
            && f.throw_pose.is_none()
            && f.taunt == 0)
}

#[cfg(test)]
#[path = "coach_tests.rs"]
mod tests;
