use super::*;

#[test]
fn landing_during_wall_recoil_has_equal_spacing_for_both_player_slots() {
    for attacker in [0, 1] {
        for direction in [-1.0, 1.0] {
            let mut game = Match::new();
            game.phase = Phase::Fighting;
            let victim = 1 - attacker;
            let wall = if direction > 0.0 {
                ARENA_RIGHT
            } else {
                ARENA_LEFT
            };
            game.fighters[victim].x = wall;
            game.fighters[victim].stun = 25;
            game.fighters[victim].vx = direction * 5.0;
            game.fighters[attacker].x = wall - direction * 48.0;
            game.fighters[attacker].y = 0.2;
            game.fighters[attacker].vy = -1.0;
            game.step([Input::default(); 2]);
            assert_eq!(game.fighters[attacker].y, 0.0);
            assert_eq!(
                (game.fighters[victim].x - game.fighters[attacker].x).abs(),
                53.0,
                "attacker={attacker}, direction={direction}"
            );
        }
    }
}

fn ready(attacker: usize, direction: f32, corner: bool) -> Match {
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    let target = if corner {
        if direction > 0.0 {
            ARENA_RIGHT
        } else {
            ARENA_LEFT
        }
    } else {
        512.0
    };
    game.fighters[1 - attacker].x = target;
    game.fighters[attacker].x = target - direction * 70.0;
    for i in 0..2 {
        game.fighters[i].facing = if i == attacker { direction } else { -direction };
    }
    game
}

fn jab(direction: f32, low: bool) -> Input {
    Input {
        light: true,
        down: low,
        right: direction > 0.0,
        left: direction < 0.0,
        ..Input::default()
    }
}

#[test]
fn repeated_jabs_leave_real_guard_punish_and_jump_windows_on_both_sides() {
    for attacker in [0, 1] {
        for direction in [-1.0, 1.0] {
            for corner in [false, true] {
                for low in [false, true] {
                    let mut game = ready(attacker, direction, corner);
                    let defender = 1 - attacker;
                    let mut blocked = false;
                    let mut punished = false;
                    let mut punish_tick = 0;
                    for tick in 0..65 {
                        let f = &game.fighters[defender];
                        let punish = blocked && f.stun <= 5;
                        let mut inputs = [Input::default(); 2];
                        inputs[attacker] = jab(direction, low);
                        inputs[defender] = Input {
                            guard: !punish,
                            down: low,
                            kick: punish,
                            ..Input::default()
                        };
                        game.step(inputs);
                        blocked |= game
                            .events
                            .iter()
                            .any(|event| matches!(event, Event::Hit { blocked: true, .. }));
                        if game.fighters[attacker].hp < MAX_HP {
                            punished = true;
                            punish_tick = tick;
                            break;
                        }
                    }
                    assert!(
                        blocked && punished,
                        "attacker={attacker} direction={direction} corner={corner} low={low}"
                    );
                    assert_eq!(game.fighters[defender].hp, MAX_HP);
                    assert_eq!(game.fighters[attacker].hp, MAX_HP - Move::Kick.damage());
                    assert_eq!(
                        punish_tick,
                        12 + AttackId::resolve(Move::Light, jab(direction, low), false, direction)
                            .spec()
                            .startup as usize
                            + Move::Kick.startup() as usize
                    );

                    let mut game = ready(attacker, direction, corner);
                    let mut inputs = [Input::default(); 2];
                    inputs[attacker] = jab(direction, low);
                    press_to_contact(&mut game, Move::Light, inputs);
                    assert_eq!(game.fighters[defender].hp, MAX_HP - Move::Light.damage());
                    let mut launched = false;
                    for _ in 0..75 {
                        inputs[defender] = Input {
                            jump: game.fighters[defender].stun <= 4 && !launched,
                            left: direction > 0.0,
                            right: direction < 0.0,
                            ..Input::default()
                        };
                        game.step(inputs);
                        launched |= game.fighters[defender].y > 0.0;
                    }
                    assert!(launched);
                    assert_eq!(game.fighters[defender].hp, MAX_HP - Move::Light.damage(),
                        "escape attacker={attacker} direction={direction} corner={corner} low={low}");
                }
            }
        }
    }
}

#[test]
fn jab_contact_and_recovery_measurements() {
    for blocked in [false, true] {
        let mut gaps = Vec::new();
        for corner in [false, true] {
            let mut game = ready(0, 1.0, corner);
            let defend = Input {
                guard: blocked,
                ..Input::default()
            };
            press_to_contact(&mut game, Move::Light, [jab(1.0, false), defend]);
            let mut recovering = 0;
            let mut actionable = None;
            for tick in 1..45 {
                game.step([Input::default(), defend]);
                if game.hitstop == 0 && game.fighters[1].stun == 0 {
                    actionable.get_or_insert(tick);
                    recovering += usize::from(game.fighters[0].attack.is_some());
                }
            }
            println!("blocked={blocked} corner={corner} actionable={actionable:?} recovery={recovering} gap={}",
                game.fighters[1].x - game.fighters[0].x);
            assert_eq!(actionable, Some(if blocked { 11 } else { 19 }));
            assert_eq!(recovering, if blocked { 13 } else { 7 });
            gaps.push(game.fighters[1].x - game.fighters[0].x);
        }
        assert!((gaps[0] - gaps[1]).abs() < 0.001);
    }
}

#[test]
fn held_away_at_either_wall_blocks_sustained_jab_mashing_without_chip() {
    for attacker in [0, 1] {
        for direction in [-1.0, 1.0] {
            for low in [false, true] {
                let mut game = ready(attacker, direction, true);
                let mut blocks = 0;
                for _ in 0..180 {
                    let mut inputs = [Input::default(); 2];
                    inputs[attacker] = jab(direction, low);
                    inputs[1 - attacker] = Input {
                        down: low,
                        right: direction > 0.0,
                        left: direction < 0.0,
                        ..Input::default()
                    };
                    game.step(inputs);
                    blocks += game
                        .events
                        .iter()
                        .filter(|event| matches!(event, Event::Hit { blocked: true, .. }))
                        .count();
                    assert_eq!(game.fighters[1 - attacker].hp, MAX_HP);
                    assert!(!game.combos[attacker].active);
                    assert!((game.fighters[0].x - game.fighters[1].x).abs() >= 48.0);
                }
                assert!(blocks >= 4, "must exercise repeated contacts, got {blocks}");
            }
        }
    }
}

#[test]
fn deliberate_confirm_chains_work_in_both_corners_and_raw_jabs_never_chain() {
    for attacker in [0, 1] {
        for direction in [-1.0, 1.0] {
            for finisher in [Move::Solar, Move::SolarClub] {
                let mut game = ready(attacker, direction, true);
                for kind in [Move::Light, Move::Kick, Move::Heavy, finisher] {
                    let mut inputs = [Input::default(); 2];
                    inputs[attacker] = Input {
                        light: kind == Move::Light,
                        kick: kind == Move::Kick,
                        heavy: kind == Move::Heavy,
                        special: kind == Move::Solar,
                        special2: kind == Move::SolarClub,
                        ..Input::default()
                    };
                    inputs[1 - attacker].guard = kind != Move::Light;
                    press_to_contact(&mut game, kind, inputs);
                    while game.hitstop > 0 {
                        game.step([Input::default(); 2]);
                    }
                }
                for _ in 0..8 {
                    if game.combos[attacker].hits == 4 {
                        break;
                    }
                    game.step([Input::default(); 2]);
                }
                assert_eq!(game.combos[attacker].hits, 4);
                assert_eq!(
                    game.combos[attacker].damage,
                    if finisher == Move::Solar { 335 } else { 359 }
                );
                assert!(game.combos[attacker].active);
                let bound: u64 = [Move::Light, Move::Kick, Move::Heavy, finisher]
                    .iter()
                    .map(|kind| u64::from(kind.startup() + 1 + kind.hitstop(false)))
                    .sum();
                assert!(game.tick <= bound + 8);
            }
            let mut game = ready(attacker, direction, true);
            let mut hits = 0;
            for _ in 0..150 {
                let mut inputs = [Input::default(); 2];
                inputs[attacker] = jab(direction, false);
                game.step(inputs);
                if game
                    .events
                    .iter()
                    .any(|event| matches!(event, Event::Hit { blocked: false, .. }))
                {
                    hits += 1;
                    assert_eq!(game.combos[attacker].hits, 1);
                    assert_eq!(game.combos[attacker].damage, 45);
                }
            }
            assert!(hits >= 4);
        }
    }
}
