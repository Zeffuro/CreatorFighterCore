use super::{AttackPhase, Fighter, HitLevel, Move, Phase};

pub fn fighter_pose(f: &Fighter, phase: Phase, rival: bool, _clock: u64) -> (&'static str, usize) {
    if f.character == super::CharacterId::Powerhouse {
        return super::powerhouse_pose::pose(f, phase, rival, _clock);
    }
    if f.hp == 0 {
        return ("knockdown", (f.animation_tick as usize / 5).min(3));
    }
    if let Phase::RoundEnd {
        winner: Some(winner),
        ..
    } = phase
    {
        if winner == usize::from(rival) {
            return ("win", (f.animation_tick as usize / 10).min(3));
        }
    }
    if matches!(phase,Phase::MatchEnd{winner} if winner==usize::from(rival)) {
        return ("win", 3);
    }
    if let Some(pose) = f.throw_pose {
        if f.throw_character == super::CharacterId::Powerhouse {
            return match pose {
                super::ThrowPose::Attacker(age) => (
                    "throw_over_attacker",
                    super::powerhouse_pose::throw_frame(age),
                ),
                super::ThrowPose::Victim(age) => (
                    "throw_over_victim",
                    super::powerhouse_pose::throw_frame(age),
                ),
            };
        }
        return match pose {
            super::ThrowPose::Attacker(age) => {
                ("throw_over_attacker", super::throw_motion::frames(age).0)
            }
            super::ThrowPose::Victim(age) => {
                ("throw_over_victim", super::throw_motion::frames(age).1)
            }
        };
    }
    if f.knockdown > 0 {
        if f.hit_kind == Some(Move::Throw) && f.y > 0.0 {
            return ("throw_victim", 1);
        }
        if f.hit_kind == Some(Move::SolarClub) && f.y > 0.0 && f.animation_tick < 10 {
            return ("hit_launch", 0);
        }
        if f.knockdown > 18 {
            return ("knockdown", ((63 - f.knockdown) as usize / 5).min(3));
        }
        return ("get_up", ((18 - f.knockdown) as usize / 5).min(3));
    }
    if f.guarding || f.guard_flash > 0 {
        return (if f.crouching { "crouch_block" } else { "block" }, 1);
    }
    if f.stun > 0 {
        if f.hit_kind == Some(Move::Heavy) && f.animation_tick < 16 {
            return ("hit_heavy", usize::from(f.animation_tick >= 8));
        }
        return ("hit", (f.animation_tick as usize / 4).min(3));
    }
    if let Some(a) = f.attack {
        if a.spec().stance == super::AttackStance::Air && f.y == 0.0 {
            return ("jump", 3);
        }
        if a.kind == Move::Throw {
            if a.connected {
                return ("throw_over_attacker", 3);
            }
            return (
                "throw_attacker",
                if a.tick <= 7 {
                    0
                } else if a.tick <= 12 {
                    1
                } else {
                    2
                },
            );
        }
        if a.kind == Move::Heavy {
            let frame = match a.kind.phase(a.tick) {
                AttackPhase::Startup if a.tick <= 4 => 0,
                AttackPhase::Startup if a.tick <= 10 => 1,
                AttackPhase::Startup => 2,
                AttackPhase::Active => {
                    if a.level == HitLevel::Low {
                        4
                    } else {
                        3
                    }
                }
                AttackPhase::FollowThrough => {
                    if a.tick <= 22 {
                        4
                    } else {
                        5
                    }
                }
                AttackPhase::Recovery if a.tick <= 34 => 5,
                AttackPhase::Recovery => return ("club_heavy", if a.tick <= 42 { 2 } else { 3 }),
            };
            return ("heavy_impact", frame);
        }
        if a.kind == Move::Solar {
            return (
                if a.tick <= 37 {
                    "solar_impact"
                } else {
                    "solar"
                },
                match a.tick {
                    0..=8 => 0,
                    9..=20 => 1,
                    21..=37 => 2,
                    38..=50 => 2,
                    _ => 3,
                },
            );
        }
        if a.kind == Move::SolarClub {
            return match a.kind.phase(a.tick) {
                AttackPhase::Startup if a.tick <= 7 => ("heavy_impact", 0),
                AttackPhase::Startup => ("solar_club_impact", 0),
                AttackPhase::Active => ("solar_club_impact", 1),
                AttackPhase::FollowThrough => ("solar_club_impact", 2),
                AttackPhase::Recovery if a.tick <= 43 => ("heavy_impact", 5),
                AttackPhase::Recovery => ("club_heavy", if a.tick <= 54 { 2 } else { 3 }),
            };
        }
        if a.kind == Move::Light || a.id == super::AttackId::ForwardKick {
            return (
                a.spec().pose_profile,
                match a.spec().phase(a.tick) {
                    AttackPhase::Startup => 0,
                    AttackPhase::Active => 1,
                    AttackPhase::FollowThrough => 2,
                    AttackPhase::Recovery => 3,
                },
            );
        }
        let clip = match a.kind {
            Move::Kick => {
                if a.id == super::AttackId::AirKick {
                    "air_kick"
                } else if a.level == HitLevel::Low {
                    "low_kick"
                } else {
                    "kick"
                }
            }
            Move::SolarClub => "solar_club",
            Move::Heavy => "club_heavy",
            _ => {
                if a.level == HitLevel::Low {
                    "club_heavy"
                } else {
                    "club_light"
                }
            }
        };
        let frame = match a.kind.phase(a.tick) {
            AttackPhase::Startup => match a.kind {
                Move::Heavy if a.tick > 6 => 2,
                Move::Kick if a.tick > 4 => 1,
                Move::Kick if a.id == super::AttackId::AirKick || a.level == HitLevel::Low => 2,
                Move::SolarClub if a.tick > 8 => return ("club_heavy", 2),
                Move::SolarClub => 2,
                _ => 3,
            },
            AttackPhase::Active => 0,
            AttackPhase::FollowThrough => 1,
            AttackPhase::Recovery => {
                let elapsed =
                    a.tick - a.kind.startup() - a.kind.active() - a.kind.follow_through() - 1;
                2 + (usize::from(elapsed) * 2 / usize::from(a.kind.recovery())).min(1)
            }
        };
        return (clip, frame);
    }
    if f.taunt > 0 {
        return ("taunt", ((40 - f.taunt) as usize / 10).min(3));
    }
    if f.y > 0.0 {
        return (
            "jump",
            if f.vy > 1.0 {
                0
            } else if f.vy > -1.0 {
                1
            } else {
                2
            },
        );
    }
    if f.landing > 0 {
        return ("jump", 3);
    }
    if f.crouching {
        return ("crouch", if f.animation_tick < 3 { 0 } else { 1 });
    }
    if f.walking {
        return (
            if f.walking_backward {
                "walk_backward"
            } else {
                "walk_forward"
            },
            (f.animation_tick as usize / 6) % 4,
        );
    }
    if let Phase::Intro(ticks) = phase {
        if ticks > 50 {
            return ("taunt", ((90 - ticks) as usize / 10).min(3));
        }
    }
    ("idle", (f.animation_tick as usize / 8) % 6)
}
