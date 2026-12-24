use serde::Serialize;

use super::{independently_actionable, AttackId, Event, Match, Phase};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IntervalKind {
    TrueCombo,
    Gap,
    PressureReset,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ContactInterval {
    pub from: String,
    pub to: String,
    pub previous_contact_tick: u64,
    pub contact_tick: u64,
    pub first_actionable_tick: Option<u64>,
    pub actionable_ticks: u64,
    pub guard_recovery_ticks: u64,
    pub blocked: bool,
    pub kind: IntervalKind,
}

#[derive(Clone, Debug)]
struct Pending {
    id: AttackId,
    tick: u64,
    blocked: bool,
    first_actionable_tick: Option<u64>,
    actionable_ticks: u64,
    guard_recovery_ticks: u64,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct AttackIntervals {
    pub latest: [Option<ContactInterval>; 2],
    #[serde(skip)]
    pending: [Option<Pending>; 2],
    #[serde(skip)]
    round: Option<u16>,
}

impl AttackIntervals {
    pub(super) fn observe(&mut self, before: &Match, after: &Match, events: &[Event]) {
        if self.round != Some(before.round) {
            *self = Self::default();
            self.round = Some(before.round);
        }
        if before.phase != Phase::Fighting {
            return;
        }
        for (player, pending) in self.pending.iter_mut().enumerate() {
            let Some(pending) = pending else { continue };
            if independently_actionable(before, 1 - player) {
                pending.first_actionable_tick.get_or_insert(before.tick);
                pending.actionable_ticks += 1;
            }
            let f = &before.fighters[1 - player];
            // Guard is checked after stun decrements, one step before a fresh attack can start.
            if before.hitstop == 0
                && f.hp > 0
                && f.y == 0.0
                && f.stun == 1
                && f.knockdown <= 1
                && f.attack.is_none()
                && f.throw_pose.is_none()
                && f.taunt == 0
            {
                pending.guard_recovery_ticks += 1;
            }
        }
        for event in events {
            if let Event::Hit {
                attacker,
                attack_id,
                blocked,
                combo_hit,
                ..
            } = *event
            {
                if let Some(previous) = self.pending[attacker].take() {
                    let kind = if previous.blocked || blocked {
                        IntervalKind::PressureReset
                    } else if previous.actionable_ticks > 0 || previous.guard_recovery_ticks > 0 {
                        IntervalKind::Gap
                    } else if combo_hit > 1 {
                        IntervalKind::TrueCombo
                    } else {
                        IntervalKind::PressureReset
                    };
                    self.latest[attacker] = Some(ContactInterval {
                        from: format!("{:?}", previous.id),
                        to: format!("{attack_id:?}"),
                        previous_contact_tick: previous.tick,
                        contact_tick: after.tick,
                        first_actionable_tick: previous.first_actionable_tick,
                        actionable_ticks: previous.actionable_ticks,
                        guard_recovery_ticks: previous.guard_recovery_ticks,
                        blocked,
                        kind,
                    });
                }
                self.pending[attacker] = Some(Pending {
                    id: attack_id,
                    tick: after.tick,
                    blocked,
                    first_actionable_tick: None,
                    actionable_ticks: 0,
                    guard_recovery_ticks: 0,
                });
            }
        }
        if after.phase != Phase::Fighting {
            self.pending = [None, None];
        }
    }
}
