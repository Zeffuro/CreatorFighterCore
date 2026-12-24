use super::*;
use crate::replay::{replay, RecordedFrame, Snapshot};

fn ready(attacker: usize, direction: f32, distance: f32) -> Match {
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    game.fighters[attacker].x = 512.0 - direction * distance * 0.5;
    game.fighters[1 - attacker].x = 512.0 + direction * distance * 0.5;
    game.fighters[attacker].facing = direction;
    game.fighters[1 - attacker].facing = -direction;
    game
}
fn guard() -> Input {
    Input {
        guard: true,
        ..Input::default()
    }
}
fn light() -> Input {
    Input {
        light: true,
        ..Input::default()
    }
}
fn command(kind: Move) -> Input {
    Input {
        special: kind == Move::Solar,
        special2: kind == Move::SolarClub,
        ..Input::default()
    }
}
fn towards(direction: f32) -> Input {
    Input {
        left: direction > 0.0,
        right: direction < 0.0,
        ..Input::default()
    }
}
fn step(game: &mut Match, attacker: usize, attack: Input, defense: Input) {
    let mut inputs = [Input::default(); 2];
    inputs[attacker] = attack;
    inputs[1 - attacker] = defense;
    game.step(inputs);
}

#[test]
fn specials_have_four_committed_phases_and_only_club_active_boxes_hit() {
    for attacker in 0..2 {
        for direction in [-1.0, 1.0] {
            for (kind, startup, active, follow, recovery) in [
                (Move::Solar, 20, 1, 8, 36),
                (Move::SolarClub, 18, 4, 10, 32),
            ] {
                assert_eq!(
                    (
                        kind.startup(),
                        kind.active(),
                        kind.follow_through(),
                        kind.recovery()
                    ),
                    (startup, active, follow, recovery)
                );
                let mut game = ready(attacker, direction, 450.0);
                step(&mut game, attacker, command(kind), Input::default());
                for tick in 1..kind.total() {
                    if tick > 1 {
                        game.step([Input::default(); 2]);
                    }
                    let f = &game.fighters[attacker];
                    assert_eq!(f.attack.unwrap().tick, tick);
                    let phase = if tick <= startup {
                        AttackPhase::Startup
                    } else if tick <= startup + active {
                        AttackPhase::Active
                    } else if tick <= startup + active + follow {
                        AttackPhase::FollowThrough
                    } else {
                        AttackPhase::Recovery
                    };
                    assert_eq!(kind.phase(tick), phase);
                    assert_eq!(
                        f.hitbox().is_some(),
                        kind == Move::SolarClub && phase == AttackPhase::Active
                    );
                }
                game.step([Input::default(); 2]);
                assert!(game.fighters[attacker].attack.is_none());
            }
        }
    }
}

#[test]
fn solar_charge_releases_one_slower_large_projectile_with_real_edge_contact() {
    for attacker in 0..2 {
        for direction in [-1.0, 1.0] {
            let mut game = ready(attacker, direction, 320.0);
            step(&mut game, attacker, command(Move::Solar), Input::default());
            assert_eq!(game.fighters[attacker].attack.unwrap().tick, 1);
            assert_eq!(
                fighter_pose(
                    &game.fighters[attacker],
                    game.phase,
                    attacker == 1,
                    game.tick
                ),
                ("solar_impact", 0)
            );
            for _ in 1..20 {
                game.step([Input::default(); 2]);
                assert!(game.projectiles.is_empty());
            }
            game.step([Input::default(); 2]);
            assert_eq!(game.fighters[attacker].attack.unwrap().tick, 21);
            assert_eq!(game.projectiles.len(), 1);
            let mut shots = usize::from(game.events.contains(&Event::Shot));
            let mut last_x = game.projectiles[0].x;
            let mut contacted = false;
            for _ in 0..60 {
                let next_x = last_x + direction * 5.4;
                let target = &game.fighters[1 - attacker];
                let large = Box2 {
                    x: next_x - 18.0,
                    y: 98.0,
                    w: 36.0,
                    h: 32.0,
                };
                let old = Box2 {
                    x: next_x - 12.0,
                    y: 104.0,
                    w: 24.0,
                    h: 20.0,
                };
                let expected = target.overlaps_hurtboxes(large);
                let old_contact = target.overlaps_hurtboxes(old);
                game.step([Input::default(); 2]);
                shots += usize::from(game.events.contains(&Event::Shot));
                if game.events.iter().any(|e| {
                    matches!(
                        e,
                        Event::Hit {
                            kind: Move::Solar,
                            ..
                        }
                    )
                }) {
                    assert!(expected);
                    assert!(
                        !old_contact,
                        "new projectile must contact before the old narrow footprint"
                    );
                    assert_eq!(game.fighters[1 - attacker].hp, MAX_HP - 180);
                    contacted = true;
                    break;
                }
                assert!(!expected);
                let p = &game.projectiles[0];
                assert!((p.x - next_x).abs() < 0.001);
                last_x = p.x;
            }
            assert!(contacted);
            assert_eq!(shots, 1);
        }
    }
}

#[test]
fn raw_special_startups_lose_to_point_blank_light_before_any_release() {
    for attacker in 0..2 {
        for direction in [-1.0, 1.0] {
            for kind in [Move::Solar, Move::SolarClub] {
                let mut game = ready(attacker, direction, 70.0);
                step(&mut game, attacker, command(kind), light());
                for _ in 0..5 {
                    game.step([Input::default(); 2]);
                }
                assert_eq!(game.fighters[attacker].hp, MAX_HP - 45);
                assert!(game.fighters[attacker].attack.is_none());
                for _ in 0..30 {
                    game.step([Input::default(); 2]);
                    assert!(!game.events.contains(&Event::Shot));
                    assert!(game.projectiles.is_empty());
                    assert_eq!(game.fighters[1 - attacker].hp, MAX_HP);
                }
            }
        }
    }
}

#[test]
fn predicted_jump_evades_solar_and_descending_kick_punishes_recovery() {
    for attacker in 0..2 {
        for direction in [-1.0, 1.0] {
            let mut game = ready(attacker, direction, 70.0);
            step(
                &mut game,
                attacker,
                command(Move::Solar),
                Input {
                    jump: true,
                    ..Input::default()
                },
            );
            let mut punished = false;
            for tick in 2..=63 {
                step(
                    &mut game,
                    attacker,
                    guard(),
                    Input {
                        kick: tick == 50,
                        ..Input::default()
                    },
                );
                assert_eq!(game.fighters[1 - attacker].hp, MAX_HP);
                if game.fighters[attacker].hp < MAX_HP {
                    assert!(tick < 65);
                    assert!(!game.fighters[attacker].blockstun);
                    punished = true;
                    break;
                }
            }
            assert!(
                punished,
                "predicted neutral jump should permit a descending recovery punish"
            );
        }
    }
}

#[test]
fn solar_block_creates_push_and_stun_but_chip_cannot_kill_and_recovery_is_punishable() {
    for attacker in 0..2 {
        for direction in [-1.0, 1.0] {
            let mut game = ready(attacker, direction, 70.0);
            game.fighters[1 - attacker].hp = 10;
            step(&mut game, attacker, command(Move::Solar), guard());
            for _ in 0..20 {
                step(&mut game, attacker, Input::default(), guard());
            }
            let victim = &game.fighters[1 - attacker];
            assert_eq!(victim.hp, 1);
            assert_eq!(victim.stun, 18);
            assert!(victim.blockstun);
            assert_eq!(victim.vx, direction * 3.6);
            assert_eq!(game.hitstop, 3);
            let before_gap = (game.fighters[0].x - game.fighters[1].x).abs();
            while game.hitstop > 0 || game.fighters[1 - attacker].stun > 0 {
                step(&mut game, attacker, guard(), guard());
            }
            assert!((game.fighters[0].x - game.fighters[1].x).abs() > before_gap + 15.0);
            for _ in 0..3 {
                step(&mut game, attacker, guard(), towards(direction));
            }
            step(&mut game, attacker, guard(), light());
            for _ in 0..5 {
                step(&mut game, attacker, guard(), Input::default());
            }
            assert_eq!(game.fighters[attacker].hp, MAX_HP - 45);
            assert!(!game.fighters[attacker].blockstun);
        }
    }
}

#[test]
fn club_is_close_range_and_raw_whiff_or_block_permits_a_recovery_punish() {
    for attacker in 0..2 {
        for direction in [-1.0, 1.0] {
            for blocked in [false, true] {
                let mut game = ready(attacker, direction, if blocked { 70.0 } else { 220.0 });
                step(
                    &mut game,
                    attacker,
                    command(Move::SolarClub),
                    Input {
                        guard: blocked,
                        ..Input::default()
                    },
                );
                for _ in 0..22 {
                    step(
                        &mut game,
                        attacker,
                        guard(),
                        Input {
                            guard: blocked,
                            ..Input::default()
                        },
                    );
                }
                assert_eq!(game.fighters[1 - attacker].hp, MAX_HP);
                while game.hitstop > 0 || game.fighters[1 - attacker].stun > 0 {
                    step(&mut game, attacker, guard(), guard());
                }
                if !blocked {
                    for _ in 0..20 {
                        step(&mut game, attacker, guard(), towards(direction));
                    }
                }
                step(&mut game, attacker, guard(), light());
                for _ in 0..5 {
                    step(&mut game, attacker, guard(), Input::default());
                }
                assert_eq!(game.fighters[attacker].hp, MAX_HP - 45, "blocked={blocked}");
                assert!(!game.fighters[attacker].blockstun);
            }
            for kind in [Move::Solar, Move::SolarClub] {
                let mut game = ready(attacker, direction, 250.0);
                step(&mut game, attacker, command(kind), Input::default());
                for _ in 0..64 {
                    game.step([Input::default(); 2]);
                }
                assert_eq!(
                    game.fighters[1 - attacker].hp,
                    if kind == Move::Solar {
                        MAX_HP - 180
                    } else {
                        MAX_HP
                    }
                );
            }
        }
    }
}

#[test]
fn club_contact_launches_once_and_snapshots_preserve_flight_launch_and_late_buffers() {
    for attacker in 0..2 {
        for direction in [-1.0, 1.0] {
            for kind in [Move::Solar, Move::SolarClub] {
                let mut game = ready(
                    attacker,
                    direction,
                    if kind == Move::Solar { 450.0 } else { 70.0 },
                );
                step(&mut game, attacker, command(kind), Input::default());
                for _ in 0..kind.startup() {
                    game.step([Input::default(); 2]);
                }
                if kind == Move::SolarClub {
                    let victim = &game.fighters[1 - attacker];
                    assert_eq!(game.hitstop, 14);
                    assert_eq!((victim.knockdown, victim.stun), (63, 63));
                    assert_eq!((victim.vx, victim.vy), (direction * 10.5, 6.8));
                    assert_eq!(
                        fighter_pose(victim, game.phase, attacker == 0, game.tick),
                        ("hit_launch", 0)
                    );
                    assert_eq!(victim.hp, MAX_HP - 220);
                } else {
                    assert_eq!(game.projectiles.len(), 1);
                }
                let snapshot = Snapshot::capture(&game);
                let frames: Vec<_> = (game.tick..game.tick + 90)
                    .map(|tick| {
                        let mut inputs = [Input::default(); 2];
                        inputs[attacker].kick = tick == snapshot.tick() + 3;
                        inputs[1 - attacker].jump = tick == snapshot.tick() + 4;
                        inputs[1 - attacker].guard = tick % 7 < 3;
                        RecordedFrame { tick, inputs }
                    })
                    .collect();
                let reference = replay(&snapshot, &frames).unwrap();
                for split in [1, 7, 14, 40] {
                    let midway = replay(&snapshot, &frames[..split]).unwrap();
                    let restored = replay(&Snapshot::capture(&midway), &frames[split..]).unwrap();
                    assert_eq!(Snapshot::capture(&reference), Snapshot::capture(&restored));
                }
                assert_eq!(
                    reference.fighters[1 - attacker].hp,
                    if kind == Move::SolarClub {
                        MAX_HP - 220
                    } else {
                        MAX_HP - 180
                    }
                );
            }
            let mut buffered = ready(attacker, direction, 450.0);
            step(
                &mut buffered,
                attacker,
                command(Move::Solar),
                Input::default(),
            );
            for _ in 1..60 {
                buffered.step([Input::default(); 2]);
            }
            step(
                &mut buffered,
                attacker,
                Input {
                    kick: true,
                    ..Input::default()
                },
                Input::default(),
            );
            for _ in 0..4 {
                buffered.step([Input::default(); 2]);
            }
            assert!(buffered.fighters[attacker].attack.is_none());
            buffered.step([Input::default(); 2]);
            assert_eq!(buffered.fighters[attacker].attack.unwrap().kind, Move::Kick);
        }
    }
}

#[test]
fn meter_cost_is_debited_once_and_insufficient_commands_do_not_activate() {
    assert_eq!((MAX_METER, FUTURE_SUPER_METER_COST), (100.0, 100.0));
    for attacker in 0..2 {
        for kind in [Move::Solar, Move::SolarClub] {
            assert_eq!(
                kind.meter_cost(),
                if kind == Move::Solar { 60.0 } else { 80.0 }
            );
            let mut game = ready(attacker, 1.0, 450.0);
            step(&mut game, attacker, command(kind), Input::default());
            assert!(
                (game.fighters[attacker].energy - (100.0 - kind.meter_cost() + 0.085)).abs()
                    < 0.001
            );
            let mut swings = 1;
            for _ in 1..65 {
                game.step([Input::default(); 2]);
                swings += usize::from(game.events.contains(&Event::Swing(kind)));
            }
            assert_eq!(swings, 1);
            assert!(
                (game.fighters[attacker].energy - (100.0 - kind.meter_cost() + 65.0 * 0.085)).abs()
                    < 0.001
            );
            let mut insufficient = ready(attacker, 1.0, 450.0);
            insufficient.fighters[attacker].energy = kind.meter_cost() - 1.0;
            step(&mut insufficient, attacker, command(kind), Input::default());
            for _ in 0..6 {
                assert!(insufficient.fighters[attacker].attack.is_none());
                assert!(insufficient.projectiles.is_empty());
                assert!(!insufficient.events.contains(&Event::Swing(kind)));
                insufficient.step([Input::default(); 2]);
            }
            let mut full = ready(attacker, 1.0, 450.0);
            for _ in 0..10 {
                full.step([Input::default(); 2]);
            }
            assert_eq!(full.fighters[attacker].energy, MAX_METER);
        }
    }
}
