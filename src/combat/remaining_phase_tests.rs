use super::*;

fn ready(attacker: usize, direction: f32) -> Match {
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    game.fighters[attacker].x = 512.0 - direction * 35.0;
    game.fighters[1 - attacker].x = 512.0 + direction * 35.0;
    game.fighters[attacker].facing = direction;
    game.fighters[1 - attacker].facing = -direction;
    game
}

#[test]
fn kick_variants_and_club_show_real_windup_profiles_without_early_contacts() {
    for attacker in [0, 1] {
        for direction in [-1.0, 1.0] {
            for variant in 0..4 {
                let mut game = ready(attacker, direction);
                let kind = if variant == 3 {
                    Move::SolarClub
                } else {
                    Move::Kick
                };
                if variant == 2 {
                    for fighter in &mut game.fighters {
                        fighter.y = 100.0;
                        fighter.vy = 4.0;
                    }
                }
                let mut inputs = [Input::default(); 2];
                inputs[attacker] = Input {
                    kick: kind == Move::Kick,
                    special2: kind == Move::SolarClub,
                    down: variant == 1,
                    ..Input::default()
                };
                game.step(inputs);
                for tick in 1..=kind.startup() {
                    if tick > 1 {
                        game.step([Input::default(); 2]);
                    }
                    let f = &game.fighters[attacker];
                    let expected = match variant {
                        0 => ("kick", if tick <= 4 { 3 } else { 1 }),
                        1 => ("low_kick", if tick <= 4 { 2 } else { 1 }),
                        2 => ("air_kick", if tick <= 4 { 2 } else { 1 }),
                        _ if tick <= 7 => ("heavy_impact", 0),
                        _ => ("solar_club_impact", 0),
                    };
                    assert_eq!(
                        fighter_pose(f, game.phase, attacker == 1, game.tick),
                        expected
                    );
                    assert_eq!(f.hurtboxes(), f.hurtboxes_for_pose(expected.0, expected.1));
                    assert!(f.hitbox().is_none());
                    assert_eq!(game.fighters[1 - attacker].hp, MAX_HP);
                    assert_eq!(game.hitstop, 0);
                }
                game.step([Input::default(); 2]);
                assert_eq!(game.fighters[1 - attacker].hp, MAX_HP - kind.damage());
                let f = &game.fighters[attacker];
                assert_eq!(f.attack.unwrap().confirmed_at, Some(kind.startup() + 1));
                assert_eq!(
                    fighter_pose(f, game.phase, attacker == 1, game.tick).1,
                    usize::from(kind == Move::SolarClub)
                );
                assert!(f.hitbox().is_some());
            }
        }
    }
}

#[test]
fn kick_windup_preserves_low_and_air_overhead_guard_choices() {
    for attacker in [0, 1] {
        for direction in [-1.0, 1.0] {
            for air in [false, true] {
                for crouch_guard in [false, true] {
                    let mut game = ready(attacker, direction);
                    if air {
                        game.fighters[attacker].y = 20.0;
                        game.fighters[attacker].vy = 4.0;
                    }
                    let defender = 1 - attacker;
                    let mut inputs = [Input::default(); 2];
                    inputs[attacker] = Input {
                        kick: true,
                        down: !air,
                        ..Input::default()
                    };
                    inputs[defender] = Input {
                        guard: true,
                        down: crouch_guard,
                        ..Input::default()
                    };
                    press_to_contact(&mut game, Move::Kick, inputs);
                    let blocked = air != crouch_guard;
                    assert_eq!(
                        game.fighters[defender].hp,
                        if blocked { MAX_HP } else { MAX_HP - 90 }
                    );
                    assert!(game.events.iter().any(|event|
                        matches!(event, Event::Hit { blocked: actual, kind: Move::Kick, .. } if *actual == blocked)));
                    assert_eq!(
                        game.fighters[attacker].attack.unwrap().level,
                        if air {
                            HitLevel::Overhead
                        } else {
                            HitLevel::Low
                        }
                    );
                }
            }
        }
    }
}

#[test]
fn solar_releases_once_after_twenty_startup_ticks_and_can_be_interrupted() {
    for attacker in [0, 1] {
        for direction in [-1.0, 1.0] {
            let mut game = ready(attacker, direction);
            game.fighters[1 - attacker].x += direction * 250.0;
            let mut inputs = [Input::default(); 2];
            inputs[attacker].special = true;
            game.step(inputs);
            for tick in 1..=20 {
                if tick > 1 {
                    game.step([Input::default(); 2]);
                }
                assert!(game.projectiles.is_empty());
                assert!(!game.events.contains(&Event::Shot));
                assert_eq!(
                    fighter_pose(
                        &game.fighters[attacker],
                        game.phase,
                        attacker == 1,
                        game.tick
                    ),
                    ("solar_impact", usize::from(tick >= 9))
                );
            }
            game.step([Input::default(); 2]);
            assert_eq!(game.fighters[attacker].attack.unwrap().tick, 21);
            assert_eq!(game.projectiles.len(), 1);
            assert_eq!(game.projectiles[0].owner, attacker);
            assert_eq!(game.projectiles[0].direction, direction);
            assert!(game.events.contains(&Event::Shot));
            assert_eq!(
                fighter_pose(
                    &game.fighters[attacker],
                    game.phase,
                    attacker == 1,
                    game.tick
                ),
                ("solar_impact", 2)
            );
            let mut shots = 1;
            for _ in 0..80 {
                game.step([Input::default(); 2]);
                shots += usize::from(game.events.contains(&Event::Shot));
            }
            assert_eq!(shots, 1);

            let mut game = ready(attacker, direction);
            inputs[1 - attacker].light = true;
            press_to_contact(&mut game, Move::Light, inputs);
            assert_eq!(game.fighters[attacker].hp, MAX_HP - 45);
            assert!(game.fighters[attacker].attack.is_none());
            for _ in 0..20 {
                game.step([Input::default(); 2]);
                assert!(game.projectiles.is_empty());
                assert!(!game.events.contains(&Event::Shot));
            }
        }
    }
}

#[test]
fn supported_conversions_cover_the_confirm_window_and_expired_edges_do_not_start_later() {
    for attacker in [0, 1] {
        for direction in [-1.0, 1.0] {
            for (opener, finisher) in [(Move::Light, Move::Kick), (Move::Kick, Move::Heavy)] {
                for expired in [false, true] {
                    let mut game = ready(attacker, direction);
                    let defender = 1 - attacker;
                    let mut inputs = [Input::default(); 2];
                    inputs[attacker] = Input {
                        light: opener == Move::Light,
                        kick: opener == Move::Kick,
                        ..Input::default()
                    };
                    press_to_contact(&mut game, opener, inputs);
                    let mut guard = [Input::default(); 2];
                    guard[defender].guard = true;
                    for _ in 0..opener.hitstop(false) + opener.cancel_window() + u16::from(expired)
                    {
                        game.step(guard);
                    }
                    inputs[attacker] = Input {
                        kick: finisher == Move::Kick,
                        heavy: finisher == Move::Heavy,
                        special2: finisher == Move::SolarClub,
                        ..Input::default()
                    };
                    inputs[defender].guard = true;
                    if expired {
                        game.step(inputs);
                        assert_eq!(game.fighters[attacker].attack.unwrap().kind, opener);
                        for _ in 0..60 {
                            game.step(guard);
                            assert!(!game
                                .events
                                .iter()
                                .any(|event| matches!(event, Event::AttackStarted { .. })));
                        }
                    } else {
                        press_to_contact(&mut game, finisher, inputs);
                        assert!(game
                            .events
                            .iter()
                            .any(|event| matches!(event, Event::Hit { blocked: false, .. })));
                        assert!(game.combos[attacker].active);
                    }
                    assert_eq!(game.combos[attacker].hits, if expired { 1 } else { 2 });
                    assert_eq!(
                        game.fighters[defender].hp,
                        MAX_HP
                            - opener.damage()
                            - if expired { 0 } else { finisher.combo_damage(2) }
                    );
                }
            }
        }
    }
}

#[test]
fn actual_normal_reach_mirrors_and_kick_reward_comes_with_slower_startup() {
    let mut reach = [0; 3];
    for (index, kind) in [Move::Light, Move::Kick, Move::Heavy]
        .into_iter()
        .enumerate()
    {
        let mut mirrored = [0; 2];
        for (side, direction) in [-1.0, 1.0].into_iter().enumerate() {
            for distance in 48..=220 {
                let mut game = ready(0, direction);
                game.fighters[1].x = game.fighters[0].x + direction * distance as f32;
                press_to_contact(
                    &mut game,
                    kind,
                    [
                        Input {
                            light: kind == Move::Light,
                            kick: kind == Move::Kick,
                            heavy: kind == Move::Heavy,
                            ..Input::default()
                        },
                        Input::default(),
                    ],
                );
                if game.fighters[1].hp < MAX_HP {
                    mirrored[side] = distance;
                }
            }
        }
        assert_eq!(mirrored[0], mirrored[1]);
        assert!(mirrored[0] > 48 && mirrored[0] < 220);
        reach[index] = mirrored[0];
    }
    println!(
        "standing idle-target reach: Light={}, Kick={}, Heavy={}",
        reach[0], reach[1], reach[2]
    );
    assert!(reach[0] > reach[1]);
    assert!(Move::Light.startup() < Move::Kick.startup());
    assert!(Move::Kick.startup() < Move::Heavy.startup());
    assert_eq!(Move::Kick.damage(), Move::Light.damage() * 2);
}
