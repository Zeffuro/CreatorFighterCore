use super::*;

fn ready() -> Match {
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    game.fighters[0].x = 400.0;
    game.fighters[1].x = 470.0;
    game
}

fn step(game: &mut Match, input: Input, n: usize) {
    for _ in 0..n {
        game.step([input, Input::default()]);
    }
}

#[test]
fn cpu_blocks_and_punishes_repeated_light_without_perfect_defense() {
    let mut game = ready();
    let mut blocks = 0;
    let mut punished = 0;
    let mut landed = 0;
    for tick in 0..900 {
        let player = Input {
            right: game.fighters[0].x < game.fighters[1].x,
            left: game.fighters[0].x > game.fighters[1].x,
            light: tick % Move::Light.total() as usize == 0,
            ..Input::default()
        };
        let before = [game.fighters[0].hp, game.fighters[1].hp];
        game.step([player, game.cpu_input_with_difficulty(Difficulty::Hard)]);
        blocks += game
            .events
            .iter()
            .filter(|e| matches!(e, Event::Hit { blocked: true, .. }))
            .count();
        punished += usize::from(game.fighters[0].hp < before[0]);
        landed += usize::from(game.fighters[1].hp < before[1]);
        if !matches!(game.phase, Phase::Fighting) {
            break;
        }
    }
    assert!(
        blocks >= 2,
        "blocks={blocks}, punished={punished}, landed={landed}"
    );
    assert!(
        punished >= 2,
        "blocks={blocks}, punished={punished}, landed={landed}"
    );
    assert!(
        landed > 0,
        "CPU must leave openings outside its defensive cycle"
    );
    assert!(game.fighters[1].hp > game.fighters[0].hp);
}

#[test]
fn cpu_proactively_guards_nearby_but_not_for_the_whole_cycle() {
    let mut game = ready();
    game.tick = 20;
    let defensive = game.cpu_input();
    assert!(defensive.right && !defensive.left);
    game.tick = 120;
    let open = game.cpu_input();
    assert!(!open.right);
    game.fighters[0].attack = Some(Attack {
        id: super::AttackId::from_move(Move::Heavy, HitLevel::Mid),
        kind: Move::Heavy,
        tick: 25,
        connected: true,
        confirmed_at: None,
        level: HitLevel::Mid,
    });
    assert!(game.cpu_input().heavy || game.cpu_input().light);
}

#[test]
fn guard_pose_and_block_events_remain_visible_at_both_walls() {
    for right_wall in [false, true] {
        for low in [false, true] {
            let mut game = ready();
            let wall = if right_wall { ARENA_RIGHT } else { ARENA_LEFT };
            game.fighters[1].x = wall;
            game.fighters[0].x = wall + if right_wall { -70.0 } else { 70.0 };
            let guard = Input {
                right: right_wall,
                left: !right_wall,
                down: low,
                ..Input::default()
            };
            for _ in 0..20 {
                game.step([Input::default(), guard]);
            }
            assert_eq!(game.fighters[1].x, wall);
            assert!(game.fighters[1].guarding);
            assert_eq!(
                fighter_pose(&game.fighters[1], Phase::Fighting, true, 0).0,
                if low { "crouch_block" } else { "block" }
            );
            press_to_contact(
                &mut game,
                if low { Move::Kick } else { Move::Light },
                [
                    Input {
                        light: !low,
                        kick: low,
                        down: low,
                        ..Input::default()
                    },
                    guard,
                ],
            );
            assert_eq!(game.fighters[1].hp, MAX_HP);
            assert!(game
                .events
                .iter()
                .any(|e| matches!(e, Event::Hit { blocked: true, .. })));
            for _ in 0..35 {
                game.step([Input::default(), guard]);
            }
            assert_eq!(game.fighters[1].guard_flash, 0);
            assert!(game.fighters[1].guarding);
            game.step([Input::default(); 2]);
            assert!(!game.fighters[1].guarding);
        }
    }
}

#[test]
fn guard_readiness_excludes_attacks_hitstun_air_and_taunts() {
    let mut game = ready();
    game.step([
        Input {
            left: true,
            ..Input::default()
        },
        Input::default(),
    ]);
    assert!(game.fighters[0].guarding);
    game.step([
        Input {
            left: true,
            heavy: true,
            ..Input::default()
        },
        Input::default(),
    ]);
    assert!(!game.fighters[0].guarding);
    let mut game = ready();
    game.step([
        Input {
            left: true,
            jump: true,
            ..Input::default()
        },
        Input::default(),
    ]);
    assert!(!game.fighters[0].guarding);
    let mut game = ready();
    game.step([
        Input {
            left: true,
            taunt: true,
            ..Input::default()
        },
        Input::default(),
    ]);
    assert!(!game.fighters[0].guarding);
    game.resolve_hit(1, Move::Light, HitLevel::Mid, 470.0);
    assert!(!game.fighters[0].guarding);
}

#[test]
fn late_direction_latches_diagonal_jump_both_ways_without_late_teleport() {
    for direction in [-1.0, 1.0] {
        let mut game = ready();
        game.fighters[1].x = 850.0;
        game.step([
            Input {
                jump: true,
                ..Input::default()
            },
            Input::default(),
        ]);
        assert_eq!(game.fighters[0].vx, 0.0);
        let diagonal = Input {
            left: direction < 0.0,
            right: direction > 0.0,
            ..Input::default()
        };
        game.step([diagonal, Input::default()]);
        assert_eq!(game.fighters[0].vx, direction * 4.8);
        let reverse = Input {
            left: direction > 0.0,
            right: direction < 0.0,
            ..Input::default()
        };
        let x = game.fighters[0].x;
        game.step([reverse, Input::default()]);
        assert!((game.fighters[0].x - x) * direction > 4.0);
        assert_eq!(game.fighters[0].vx, direction * (4.8 - 0.12));
        let mut game = ready();
        game.fighters[1].x = 850.0;
        step(
            &mut game,
            Input {
                jump: true,
                ..Input::default()
            },
            1,
        );
        step(&mut game, Input::default(), 8);
        game.step([diagonal, Input::default()]);
        assert_eq!(game.fighters[0].vx, direction * 0.12);
    }
}

#[test]
fn buffered_jump_launches_after_recovery_and_stun_but_expires_early() {
    for successful in [false, true] {
        let mut game = ready();
        game.fighters[1].x = 850.0;
        step(
            &mut game,
            Input {
                heavy: true,
                ..Input::default()
            },
            1,
        );
        step(
            &mut game,
            Input::default(),
            (Move::Heavy.total() - if successful { 5 } else { 9 }) as usize,
        );
        step(
            &mut game,
            Input {
                jump: true,
                right: true,
                ..Input::default()
            },
            1,
        );
        step(
            &mut game,
            Input {
                right: true,
                ..Input::default()
            },
            12,
        );
        assert_eq!(game.fighters[0].y > 0.0, successful);
        if successful {
            assert_eq!(game.fighters[0].vx, 4.8);
        }
    }
    let mut game = ready();
    game.fighters[0].stun = 4;
    step(
        &mut game,
        Input {
            jump: true,
            ..Input::default()
        },
        1,
    );
    step(&mut game, Input::default(), 4);
    assert!(game.fighters[0].y > 0.0);
}

#[test]
fn jump_buffer_freezes_during_hitstop_and_clears_on_hit_and_round() {
    let mut game = ready();
    game.hitstop = 10;
    step(
        &mut game,
        Input {
            jump: true,
            ..Input::default()
        },
        1,
    );
    step(&mut game, Input::default(), 9);
    assert_eq!(game.fighters[0].buffered_jump, 6);
    step(&mut game, Input::default(), 1);
    assert!(game.fighters[0].y > 0.0);
    let mut game = ready();
    game.hitstop = 1;
    step(
        &mut game,
        Input {
            jump: true,
            ..Input::default()
        },
        1,
    );
    game.resolve_hit(1, Move::Light, HitLevel::Mid, 470.0);
    assert_eq!(game.fighters[0].buffered_jump, 0);
    game.fighters[0].buffered_jump = 6;
    game.hitstop = 0;
    game.time_left = 1;
    step(&mut game, Input::default(), 1);
    assert_eq!(game.fighters[0].buffered_jump, 0);
    step(&mut game, Input::default(), 120);
    assert_eq!(game.fighters[0].buffered_jump, 0);
}

#[test]
fn last_true_light_kick_timing_keeps_defender_in_hitstun() {
    let mut game = ready();
    step(
        &mut game,
        Input {
            light: true,
            ..Input::default()
        },
        1,
    );
    step(
        &mut game,
        Input::default(),
        (Move::Light.startup() + Move::Light.hitstop(false) + 6) as usize,
    );
    assert_eq!(game.fighters[0].attack.unwrap().tick, 12);
    assert!(game.fighters[1].stun > 0);
    press_to_contact(
        &mut game,
        Move::Kick,
        [
            Input {
                kick: true,
                ..Input::default()
            },
            Input::default(),
        ],
    );
    assert_eq!(game.combos[0].hits, 2);
    assert_eq!(game.combos[0].damage, 45 + 81);
    assert!(game.combos[0].active);
}

#[test]
fn raw_opposing_directions_cannot_guard_from_either_side() {
    for reversed in [false, true] {
        let mut game = ready();
        if reversed {
            game.fighters.swap(0, 1);
        }
        press_to_contact(
            &mut game,
            Move::Light,
            [
                Input {
                    light: true,
                    ..Input::default()
                },
                Input {
                    left: true,
                    right: true,
                    ..Input::default()
                },
            ],
        );
        assert_eq!(game.fighters[1].hp, MAX_HP - 45);
        assert!(!game.fighters[1].input.left && !game.fighters[1].input.right);
        assert!(!game.fighters[1].guarding);
        assert!(game
            .events
            .iter()
            .any(|e| matches!(e, Event::Hit { blocked: false, .. })));
    }
}

#[test]
fn one_frame_late_diagonal_lands_safely_at_either_wall() {
    for right_wall in [false, true] {
        let mut game = ready();
        let wall = if right_wall { ARENA_RIGHT } else { ARENA_LEFT };
        game.fighters[0].x = wall + if right_wall { -48.0 } else { 48.0 };
        game.fighters[1].x = wall;
        step(
            &mut game,
            Input {
                jump: true,
                ..Input::default()
            },
            1,
        );
        step(
            &mut game,
            Input {
                right: right_wall,
                left: !right_wall,
                ..Input::default()
            },
            1,
        );
        for _ in 0..90 {
            step(&mut game, Input::default(), 1);
            for f in &game.fighters {
                assert!((ARENA_LEFT..=ARENA_RIGHT).contains(&f.x));
            }
            if game.fighters.iter().all(|f| f.y == 0.0) {
                assert!((game.fighters[0].x - game.fighters[1].x).abs() >= 47.99);
            }
        }
    }
}
