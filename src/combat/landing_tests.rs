use super::*;

fn last_air_tick(id: AttackId, owner: usize, facing: f32, placement: u8) -> Match {
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    let root = match placement {
        1 => ARENA_LEFT,
        2 => ARENA_RIGHT,
        _ => 500.0,
    };
    game.fighters[owner] = Fighter::new(root, facing);
    game.fighters[1 - owner] = Fighter::new(
        (root + 70.0 * facing).clamp(ARENA_LEFT, ARENA_RIGHT),
        -facing,
    );
    game.fighters[owner].y = 0.1;
    game.fighters[owner].vy = -1.0;
    let mut inputs = [Input::default(); 2];
    inputs[owner] = Input {
        light: id == AttackId::AirPunch,
        kick: id == AttackId::AirKick,
        heavy: id == AttackId::AirHeavy,
        ..Input::default()
    };
    game.step(inputs);
    game
}

#[test]
fn last_air_edge_lands_directly_in_grounded_recovery_without_an_overhead() {
    for id in [AttackId::AirPunch, AttackId::AirKick, AttackId::AirHeavy] {
        for owner in 0..2 {
            for facing in [-1.0, 1.0] {
                for placement in 0..3 {
                    let game = last_air_tick(id, owner, facing, placement);
                    let mut settled = game.clone();
                    for _ in 0..id.spec().total() {
                        settled.step([Input::default(); 2]);
                    }
                    assert_eq!(
                        settled.fighters[1 - owner].hp,
                        MAX_HP,
                        "grounded {id:?} cannot produce a late Overhead"
                    );
                    let fighter = &game.fighters[owner];
                    let attack = fighter.attack.unwrap();
                    assert_eq!(fighter.y, 0.0);
                    assert_eq!(attack.id, id);
                    assert_eq!(attack.spec().phase(attack.tick), AttackPhase::Recovery);
                    assert!(fighter.hitbox().is_none());
                    assert_eq!(
                        fighter_pose(fighter, Phase::Fighting, owner == 1, 0),
                        ("jump", 3)
                    );
                    assert_eq!(game.fighters[1 - owner].hp, MAX_HP);
                }
            }
        }
    }
}

#[test]
fn landing_skips_unfinished_air_phases_but_keeps_existing_recovery_age() {
    for id in [AttackId::AirPunch, AttackId::AirKick, AttackId::AirHeavy] {
        let spec = id.spec();
        let recovery_base = spec.startup + spec.active + spec.follow;
        for tick in [
            1,
            spec.startup,
            spec.startup + 1,
            spec.startup + spec.active,
            recovery_base,
            recovery_base + 1,
            spec.total() - 2,
        ] {
            for owner in 0..2 {
                for facing in [-1.0, 1.0] {
                    for placement in 0..3 {
                        let mut game = last_air_tick(id, owner, facing, placement);
                        game.fighters[owner].y = 0.1;
                        game.fighters[owner].vy = -1.0;
                        let mut attack = Attack::new(id.move_kind(), HitLevel::Overhead, tick);
                        attack.id = id;
                        game.fighters[owner].attack = Some(attack);
                        game.step([Input::default(); 2]);
                        let expected = tick.max(recovery_base) + 1;
                        assert_eq!(game.fighters[owner].attack.unwrap().tick, expected);
                        let remaining = spec.total() - expected;
                        for age in 1..=remaining {
                            assert!(game.fighters[owner].hitbox().is_none());
                            assert_eq!(
                                fighter_pose(&game.fighters[owner], Phase::Fighting, owner == 1, 0),
                                ("jump", 3)
                            );
                            game.step([Input::default(); 2]);
                            assert_eq!(game.fighters[owner].attack.is_some(), age < remaining);
                        }
                        assert_eq!(game.fighters[1 - owner].hp, MAX_HP);
                    }
                }
            }
        }
    }
}

#[test]
fn landing_preserves_buffer_lifetime_without_air_chains_or_recovery_erasure() {
    for id in [AttackId::AirPunch, AttackId::AirKick, AttackId::AirHeavy] {
        let mut game = last_air_tick(id, 0, 1.0, 0);
        let mut input = [Input::default(); 2];
        input[0].heavy = true;
        game.step(input);
        assert_eq!(game.fighters[0].attack.unwrap().id, id);
        assert_eq!(game.fighters[0].buffered_move, Some((AttackId::Heavy, 5)));
        for _ in 0..5 {
            game.step([Input::default(); 2]);
        }
        assert!(game.fighters[0].buffered_move.is_none());
        assert_eq!(game.fighters[0].attack.unwrap().id, id);
        while game.fighters[0].attack.unwrap().tick < id.spec().total() - 2 {
            game.step([Input::default(); 2]);
        }
        game.step(input);
        assert_eq!(game.fighters[0].attack.unwrap().id, id);
        game.step([Input::default(); 2]);
        assert!(game.fighters[0].attack.is_none());
        game.step([Input::default(); 2]);
        assert_eq!(game.fighters[0].attack.unwrap().id, AttackId::Heavy);
    }
}

#[test]
fn stale_air_request_is_discarded_after_landing_without_becoming_a_ground_normal() {
    for id in [AttackId::AirPunch, AttackId::AirKick, AttackId::AirHeavy] {
        for owner in 0..2 {
            for facing in [-1.0, 1.0] {
                let mut game = Match::new();
                game.phase = Phase::Fighting;
                game.fighters[owner].facing = facing;
                game.fighters[owner].y = 0.1;
                game.fighters[owner].vy = -1.0;
                game.fighters[owner].stun = 2;
                let mut input = [Input::default(); 2];
                input[owner] = Input {
                    light: id == AttackId::AirPunch,
                    kick: id == AttackId::AirKick,
                    heavy: id == AttackId::AirHeavy,
                    ..Input::default()
                };
                game.step(input);
                assert_eq!(game.fighters[owner].y, 0.0);
                assert!(game.fighters[owner].buffered_move.is_none());
                game.step([Input::default(); 2]);
                game.step([Input::default(); 2]);
                assert!(game.fighters[owner].attack.is_none());
                assert!(game.fighters[owner].buffered_move.is_none());
                assert!(!game
                    .events
                    .iter()
                    .any(|e| matches!(e, Event::AttackStarted { .. })));
            }
        }
    }
}

#[test]
fn restored_grounded_air_attack_has_no_hitbox_even_with_an_active_age() {
    for id in [AttackId::AirPunch, AttackId::AirKick, AttackId::AirHeavy] {
        let mut fighter = Fighter::new(500.0, 1.0);
        let mut attack = Attack::new(id.move_kind(), HitLevel::Overhead, id.spec().startup + 1);
        attack.id = id;
        fighter.attack = Some(attack);
        assert!(fighter.hitbox().is_none());
        assert_eq!(
            fighter_pose(&fighter, Phase::Fighting, false, 0),
            ("jump", 3)
        );
    }
}

#[test]
fn landing_discards_old_air_edge_but_preserves_a_buffered_next_jump() {
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    game.fighters[0].y = 0.1;
    game.fighters[0].vy = -1.0;
    game.fighters[0].stun = 1;
    game.step([
        Input {
            light: true,
            jump: true,
            ..Input::default()
        },
        Input::default(),
    ]);
    assert_eq!(game.fighters[0].y, 0.0);
    assert!(game.fighters[0].buffered_move.is_none());
    assert_eq!(game.fighters[0].buffered_jump, 5);
    game.step([Input::default(); 2]);
    assert!(game.fighters[0].y > 0.0);
    assert!(game.fighters[0].attack.is_none());
    assert_eq!(game.fighters[0].buffered_jump, 0);
}
