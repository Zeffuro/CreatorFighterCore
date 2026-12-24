use super::{Attack, AttackId, CharacterId, Match};

#[derive(Clone, Copy, Debug)]
struct ConversionPolicy {
    retain_stun: bool,
    stop_powerhouse_victim_velocity: bool,
    powerhouse_pushback: Option<f32>,
}

fn edge(from: AttackId, to: AttackId) -> Option<ConversionPolicy> {
    use AttackId::*;
    let (retain_stun, powerhouse_pushback) = match (from, to) {
        (StandPunch, FollowPunch) => (true, Some(0.5)),
        (StandPunch | FollowPunch | LowPunch, StandKick | LowKick | ForwardKick) => {
            (true, Some(1.0))
        }
        (ForwardPunch | StandKick | LowKick | ForwardKick, Heavy | LowHeavy) => (true, Some(1.0)),
        (Heavy | LowHeavy, Solar | SolarClub) => (true, None),
        // Legal skips get contact pushback only, never a startup stun floor.
        (StandPunch | FollowPunch | LowPunch, Heavy | LowHeavy) => (false, Some(1.0)),
        _ => return None,
    };
    Some(ConversionPolicy {
        retain_stun,
        stop_powerhouse_victim_velocity: retain_stun,
        powerhouse_pushback,
    })
}

pub(super) fn hit_pushback(
    character: CharacterId,
    previous: Option<AttackId>,
    id: AttackId,
    raw: f32,
) -> f32 {
    if character == CharacterId::Powerhouse {
        if let Some(limit) = previous.and_then(|from| edge(from, id)?.powerhouse_pushback) {
            return raw.signum() * limit;
        }
    }
    raw
}

impl Match {
    pub(super) fn support_confirmed_conversions(&mut self, previous: [Option<Attack>; 2]) {
        for (player, previous) in previous.into_iter().enumerate() {
            let (Some(from), Some(to)) = (previous, self.fighters[player].attack) else {
                continue;
            };
            let Some(policy) = edge(from.id, to.id).filter(|policy| policy.retain_stun) else {
                continue;
            };
            let character = self.fighters[player].character;
            let victim = &mut self.fighters[1 - player];
            if from.id == to.id
                || to.tick != 1
                || from.confirmed_at.is_none()
                || !from.id.can_cancel_into(to.id)
                || !self.combos[player].active
                || self.combos[player].last_attack != Some(from.id)
                || victim.stun == 0
                || victim.blockstun
                || victim.y > 0.0
                || victim.knockdown > 0
            {
                continue;
            }
            // Accepted confirms retain enough stun for startup, without rescuing a recovered victim.
            victim.stun = victim.stun.max(to.spec().startup + 1);
            if character == CharacterId::Powerhouse && policy.stop_powerhouse_victim_velocity {
                victim.vx = 0.0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{replay::Snapshot, Input, Move, Phase};

    #[test]
    fn contact_support_requires_a_known_grounded_predecessor_and_never_reverses_or_repeats() {
        use AttackId::*;
        for (from, to, expected) in [
            (Some(StandPunch), FollowPunch, 0.5),
            (Some(FollowPunch), StandKick, 1.0),
            (Some(StandKick), Heavy, 1.0),
            (Some(StandPunch), Heavy, 1.0),
            (Some(AirKick), StandKick, 5.0),
            (Some(Solar), Heavy, 5.0),
            (Some(Throw), Heavy, 5.0),
            (Some(Heavy), StandKick, 5.0),
            (Some(StandKick), StandKick, 5.0),
            (None, FollowPunch, 5.0),
        ] {
            for sign in [-1.0, 1.0] {
                assert_eq!(
                    hit_pushback(CharacterId::Powerhouse, from, to, 5.0 * sign),
                    expected * sign
                );
                assert_eq!(
                    hit_pushback(CharacterId::Striker, from, to, 5.0 * sign),
                    5.0 * sign
                );
            }
        }
    }

    #[test]
    fn predecessor_survives_snapshot_and_recovered_or_unconfirmed_states_cannot_get_a_floor() {
        for (stun, blocked, height, knockdown, confirmed, predecessor, floor) in [
            (5, false, 0.0, 0, true, Some(AttackId::StandPunch), true),
            (0, false, 0.0, 0, true, Some(AttackId::StandPunch), false),
            (5, true, 0.0, 0, true, Some(AttackId::StandPunch), false),
            (5, false, 0.1, 0, true, Some(AttackId::StandPunch), false),
            (5, false, 0.0, 1, true, Some(AttackId::StandPunch), false),
            (5, false, 0.0, 0, false, Some(AttackId::StandPunch), false),
            (5, false, 0.0, 0, true, None, false),
        ] {
            let mut game = Match::new();
            game.phase = Phase::Fighting;
            game.fighters[0].character = CharacterId::Powerhouse;
            game.combos[0].active = true;
            game.combos[0].last_attack = predecessor;
            let mut from = Attack::new(Move::Light, super::super::HitLevel::Mid, 8);
            from.confirmed_at = confirmed.then_some(6);
            game.fighters[0].attack = Some(Attack::new(Move::Kick, super::super::HitLevel::Mid, 1));
            let victim = &mut game.fighters[1];
            victim.stun = stun;
            victim.blockstun = blocked;
            victim.y = height;
            victim.knockdown = knockdown;
            victim.vx = 2.5;
            let snapshot = Snapshot::capture(&game);
            let mut restored = snapshot.restore();
            for state in [&mut game, &mut restored] {
                state.support_confirmed_conversions([Some(from), None]);
                assert_eq!(
                    state.fighters[1].stun,
                    if floor {
                        Move::Kick.startup() + 1
                    } else {
                        stun
                    }
                );
                assert_eq!(state.fighters[1].vx, if floor { 0.0 } else { 2.5 });
                for _ in 0..40 {
                    state.step([Input::default(); 2]);
                }
            }
            assert_eq!(Snapshot::capture(&game), Snapshot::capture(&restored));
        }
    }
}
