use super::{AttackPhase, AttackStance, Fighter, Move, Phase, ThrowPose};

pub(super) fn pose(
    fighter: &Fighter,
    phase: Phase,
    rival: bool,
    _clock: u64,
) -> (&'static str, usize) {
    if fighter.hp == 0 {
        return ("knockdown", (fighter.animation_tick as usize / 5).min(3));
    }
    let winner = match phase {
        Phase::RoundEnd { winner, .. } => winner,
        Phase::MatchEnd { winner } => Some(winner),
        _ => None,
    };
    if winner == Some(usize::from(rival)) {
        return ("win", fighter.animation_tick as usize / 12 % 4);
    }
    if let Some(pose) = fighter.throw_pose {
        return match pose {
            ThrowPose::Attacker(age) => ("throw_over_attacker", throw_frame(age)),
            ThrowPose::Victim(age) => (
                "throw_over_victim",
                if fighter.throw_character == super::CharacterId::Powerhouse {
                    throw_frame(age)
                } else {
                    super::throw_motion::frames(age).1
                },
            ),
        };
    }
    if fighter.knockdown > 0 {
        if fighter.y > 0.0 {
            return ("hit_launch", if fighter.vy > 0.0 { 0 } else { 2 });
        }
        if fighter.knockdown > 18 {
            return (
                "knockdown",
                ((63_u16.saturating_sub(fighter.knockdown)) / 5).min(3) as usize,
            );
        }
        return ("get_up", ((18 - fighter.knockdown) / 5).min(3) as usize);
    }
    if fighter.guarding || fighter.guard_flash > 0 {
        return (
            if fighter.crouching {
                "crouch_block"
            } else {
                "block"
            },
            1,
        );
    }
    if fighter.stun > 0 {
        return (
            if fighter.hit_kind == Some(Move::Heavy) {
                "hit_heavy"
            } else {
                "hit"
            },
            (fighter.animation_tick as usize / 4).min(3),
        );
    }
    if let Some(attack) = fighter.attack {
        if attack.spec().stance == AttackStance::Air && fighter.y == 0.0 {
            return ("jump", 3);
        }
        if attack.kind == Move::Throw {
            if attack.connected {
                return ("throw_over_attacker", 3);
            }
            return (
                "throw_attacker",
                if attack.tick <= 5 {
                    0
                } else if attack.tick <= 7 {
                    1
                } else {
                    3
                },
            );
        }
        let frame = match attack.spec().phase(attack.tick) {
            AttackPhase::Startup => 0,
            AttackPhase::Active => 1,
            AttackPhase::FollowThrough => 2,
            AttackPhase::Recovery => 3,
        };
        let clip = match attack.kind {
            Move::Heavy => match attack.spec().stance {
                AttackStance::Low => "low_heavy",
                AttackStance::Air => "air_heavy",
                _ => "heavy_impact",
            },
            Move::Solar => "solar_impact",
            Move::SolarClub => "solar_club_impact",
            _ => attack.spec().pose_profile,
        };
        return (
            clip,
            if attack.kind == Move::Solar && frame == 3 && fighter.dumbbell_out {
                2
            } else {
                frame
            },
        );
    }
    if fighter.taunt > 0 {
        return ("taunt", ((40 - fighter.taunt) / 10).min(3) as usize);
    }
    if fighter.y > 0.0 {
        return (
            "jump",
            if fighter.vy > 1.0 {
                0
            } else if fighter.vy > -1.0 {
                1
            } else {
                2
            },
        );
    }
    if fighter.landing > 0 {
        return ("jump", 3);
    }
    if fighter.crouching {
        return ("crouch", usize::from(fighter.animation_tick >= 3));
    }
    if fighter.walking {
        return (
            if fighter.walking_backward {
                "walk_backward"
            } else {
                "walk_forward"
            },
            fighter.animation_tick as usize / 6 % 4,
        );
    }
    if matches!(phase, Phase::Intro(_)) {
        return ("intro", (usize::from(fighter.animation_tick) / 12).min(3));
    }
    ("idle", fighter.animation_tick as usize / 8 % 4)
}

pub(super) fn throw_frame(age: u16) -> usize {
    if age < 8 {
        0
    } else if age < 16 {
        1
    } else if age < super::powerhouse_throw::HIGH_THROW_RELEASE_AGE {
        2
    } else {
        3
    }
}
