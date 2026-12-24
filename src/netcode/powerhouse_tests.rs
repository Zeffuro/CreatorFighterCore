use super::*;
use crate::{CharacterId, Phase, MAX_HP};

#[test]
fn fighter_order_is_in_the_snapshot_checksum_and_preserved_by_rollback_constructors() {
    let a = Rollback::with_fighters(
        0,
        MatchRules::default(),
        [CharacterId::Powerhouse, CharacterId::Striker],
    )
    .unwrap();
    let b = Rollback::with_fighters(
        1,
        MatchRules::default(),
        [CharacterId::Striker, CharacterId::Powerhouse],
    )
    .unwrap();
    assert_eq!(a.game.fighters[0].character, CharacterId::Powerhouse);
    assert_eq!(b.game.fighters[1].character, CharacterId::Powerhouse);
    assert_ne!(
        checksum(&Snapshot::capture(a.game())),
        checksum(&Snapshot::capture(b.game()))
    );
    assert!(
        Rollback::with_fighters(2, MatchRules::default(), [CharacterId::Powerhouse; 2]).is_err()
    );
}

#[test]
fn late_powerhouse_high_throw_tech_corrects_predicted_capture_and_only_emits_one_break() {
    for local in 0..2 {
        let remote = 1 - local;
        let mut characters = [CharacterId::Striker; 2];
        characters[local] = CharacterId::Powerhouse;
        let mut peer = Rollback::with_fighters(local, MatchRules::default(), characters).unwrap();
        peer.game.phase = Phase::Fighting;
        peer.game.fighters[local].x = 400.0;
        peer.game.fighters[local].facing = 1.0;
        peer.game.fighters[remote].x = 448.0;
        peer.game.fighters[remote].facing = -1.0;
        let edge = Input {
            throw: true,
            ..Input::default()
        };
        let mut expected = peer.game.clone();
        for tick in 0..8 {
            let result = peer
                .advance(if tick == 0 { edge } else { Input::default() })
                .unwrap();
            assert!(result.advanced && result.events.is_empty());
            let mut inputs = [Input::default(); 2];
            if tick == INPUT_DELAY {
                inputs[local] = edge;
            }
            if tick == 7 {
                inputs[remote] = edge;
            }
            expected.step(inputs);
        }
        assert!(peer.game.grapple.is_some());
        let packet = (INPUT_DELAY..8)
            .rev()
            .map(|tick| (tick, if tick == 7 { pack_input(edge) } else { 0 }))
            .collect::<Vec<_>>();
        peer.receive(&packet).unwrap();
        assert!(peer.rollbacks() > 0);
        assert_eq!(Snapshot::capture(peer.game()), Snapshot::capture(&expected));
        assert!(peer.game.grapple.is_none());
        assert_eq!(peer.game.fighters[remote].hp, MAX_HP);
        let mut effects = Vec::new();
        for _ in 0..10 {
            peer.receive(&[(peer.game.tick + INPUT_DELAY, 0)]).unwrap();
            let result = peer.advance(Input::default()).unwrap();
            if result.advanced {
                expected.step([Input::default(); 2]);
            }
            effects.extend(result.events);
            assert_eq!(Snapshot::capture(peer.game()), Snapshot::capture(&expected));
        }
        assert_eq!(
            effects
                .iter()
                .filter(|event| matches!(event, Event::ThrowTech { .. }))
                .count(),
            1
        );
        assert!(!effects
            .iter()
            .any(|event| matches!(event, Event::ThrowRelease { .. })));
    }
}

#[test]
fn late_guard_restores_a_flying_dumbbell_and_confirms_one_block_and_replacement() {
    for local in 0..2 {
        for facing in [-1.0, 1.0] {
            let remote = 1 - local;
            let mut characters = [CharacterId::Striker; 2];
            characters[local] = CharacterId::Powerhouse;
            let mut peer =
                Rollback::with_fighters(local, MatchRules::default(), characters).unwrap();
            peer.game.phase = Phase::Fighting;
            peer.game.fighters[local].x = 500.0;
            peer.game.fighters[local].facing = facing;
            peer.game.fighters[remote].x = 500.0 + 200.0 * facing;
            peer.game.fighters[remote].facing = -facing;
            let mut expected = peer.game.clone();
            let mut effects = Vec::new();
            let mut saw_flight = false;
            peer.receive(&(INPUT_DELAY..24).map(|tick| (tick, 0)).collect::<Vec<_>>())
                .unwrap();
            for tick in 0..32 {
                let result = peer
                    .advance(Input {
                        special: tick == 0,
                        ..Input::default()
                    })
                    .unwrap();
                assert!(result.advanced);
                effects.extend(result.events);
                let mut inputs = [Input::default(); 2];
                inputs[local].special = tick == INPUT_DELAY;
                inputs[remote].guard = tick >= 26;
                expected.step(inputs);
                saw_flight |= peer.game.fighters[local].dumbbell_out;
            }
            assert!(saw_flight);
            assert!(peer.game.fighters[remote].hp < expected.fighters[remote].hp);
            let packet = (24..32)
                .rev()
                .map(|tick| {
                    (
                        tick,
                        pack_input(Input {
                            guard: tick >= 26,
                            ..Input::default()
                        }),
                    )
                })
                .collect::<Vec<_>>();
            peer.receive(&packet).unwrap();
            assert!(peer.rollbacks() > 0);
            assert_eq!(Snapshot::capture(peer.game()), Snapshot::capture(&expected));
            for _ in 0..80 {
                let tick = peer.game.tick;
                peer.receive(&[(
                    tick,
                    pack_input(Input {
                        guard: true,
                        ..Input::default()
                    }),
                )])
                .unwrap();
                let result = peer.advance(Input::default()).unwrap();
                assert!(result.advanced);
                effects.extend(result.events);
                let mut inputs = [Input::default(); 2];
                inputs[remote].guard = true;
                expected.step(inputs);
                assert_eq!(Snapshot::capture(peer.game()), Snapshot::capture(&expected));
            }
            assert_eq!(effects.iter().filter(|event| matches!(event, Event::DumbbellThrown { player } if *player == local)).count(), 1);
            assert_eq!(effects.iter().filter(|event| matches!(event, Event::Hit { attacker, blocked: true, .. } if *attacker == local)).count(), 1);
            assert!(!effects
                .iter()
                .any(|event| matches!(event, Event::Hit { blocked: false, .. })));
            assert!(peer.game.projectiles.is_empty());
            assert!(!peer.game.fighters[local].dumbbell_out);
        }
    }
}

#[test]
fn delayed_second_light_restores_follow_punch_identity_and_confirms_its_effects_once() {
    for local in 0..2 {
        for attacker in [CharacterId::Striker, CharacterId::Powerhouse] {
            for victim in [CharacterId::Striker, CharacterId::Powerhouse] {
                for facing in [-1.0, 1.0] {
                    let remote = 1 - local;
                    let mut characters = [victim; 2];
                    characters[remote] = attacker;
                    let mut peer =
                        Rollback::with_fighters(local, MatchRules::default(), characters).unwrap();
                    peer.game.phase = Phase::Fighting;
                    peer.game.fighters[remote].x = 500.0;
                    peer.game.fighters[remote].facing = facing;
                    peer.game.fighters[local].x = 500.0 + 70.0 * facing;
                    peer.game.fighters[local].facing = -facing;
                    peer.receive(
                        &(INPUT_DELAY..10)
                            .map(|tick| {
                                (
                                    tick,
                                    pack_input(Input {
                                        light: tick == INPUT_DELAY,
                                        ..Input::default()
                                    }),
                                )
                            })
                            .collect::<Vec<_>>(),
                    )
                    .unwrap();
                    let mut expected = peer.game.clone();
                    let mut effects = Vec::new();
                    for tick in 0..18 {
                        let result = peer
                            .advance(Input {
                                guard: tick >= 6,
                                ..Input::default()
                            })
                            .unwrap();
                        assert!(result.advanced);
                        effects.extend(result.events);
                        let mut inputs = [Input::default(); 2];
                        inputs[remote].light = tick == INPUT_DELAY || tick == 10;
                        inputs[local].guard = tick >= 8;
                        expected.step(inputs);
                    }
                    assert_ne!(Snapshot::capture(peer.game()), Snapshot::capture(&expected));
                    peer.receive(
                        &(10..18)
                            .rev()
                            .map(|tick| {
                                (
                                    tick,
                                    pack_input(Input {
                                        light: tick == 10,
                                        ..Input::default()
                                    }),
                                )
                            })
                            .collect::<Vec<_>>(),
                    )
                    .unwrap();
                    assert!(peer.rollbacks() > 0);
                    assert_eq!(Snapshot::capture(peer.game()), Snapshot::capture(&expected));
                    for _ in 0..80 {
                        peer.receive(&[(peer.game.tick, 0)]).unwrap();
                        let result = peer
                            .advance(Input {
                                guard: true,
                                ..Input::default()
                            })
                            .unwrap();
                        assert!(result.advanced);
                        effects.extend(result.events);
                        let mut inputs = [Input::default(); 2];
                        inputs[local].guard = true;
                        expected.step(inputs);
                        assert_eq!(Snapshot::capture(peer.game()), Snapshot::capture(&expected));
                    }
                    assert_eq!(peer.game.fighters[local].hp, MAX_HP - 85);
                    assert_eq!(
                        effects
                            .iter()
                            .filter(|event| matches!(event, Event::AttackStarted {
                        player, id: crate::AttackId::FollowPunch
                    } if *player == remote))
                            .count(),
                        1
                    );
                    assert_eq!(effects.iter().filter(|event| matches!(event, Event::Hit {
                        attacker: owner, attack_id: crate::AttackId::FollowPunch, combo_hit: 2, blocked: false, ..
                    } if *owner == remote)).count(), 1);
                }
            }
        }
    }
}
