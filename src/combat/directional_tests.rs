use super::*;
use crate::replay::{replay, RecordedFrame, Snapshot};

const NORMALS: [AttackId; 8] = [
    AttackId::StandPunch,
    AttackId::LowPunch,
    AttackId::ForwardPunch,
    AttackId::AirPunch,
    AttackId::StandKick,
    AttackId::LowKick,
    AttackId::ForwardKick,
    AttackId::AirKick,
];

fn ready(owner: usize, facing: f32) -> Match {
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    game.fighters[owner].x = if facing > 0.0 { 300.0 } else { 700.0 };
    game.fighters[owner].facing = facing;
    game.fighters[1 - owner].x = game.fighters[owner].x + 250.0 * facing;
    game.fighters[1 - owner].facing = -facing;
    game
}
fn edge(id: AttackId, facing: f32) -> Input {
    Input {
        light: id.family() == MoveFamily::Punch,
        kick: id.family() == MoveFamily::Kick,
        down: id.spec().stance == AttackStance::Low,
        right: matches!(id, AttackId::ForwardPunch | AttackId::ForwardKick) && facing > 0.0,
        left: matches!(id, AttackId::ForwardPunch | AttackId::ForwardKick) && facing < 0.0,
        ..Input::default()
    }
}
fn inputs(owner: usize, input: Input) -> [Input; 2] {
    let mut result = [Input::default(); 2];
    result[owner] = input;
    result
}

#[test]
fn every_normal_latches_on_sampled_edge_in_both_slots_and_facings() {
    for owner in 0..2 {
        for facing in [-1.0, 1.0] {
            for id in NORMALS {
                let mut game = ready(owner, facing);
                if id.spec().stance == AttackStance::Air {
                    game.fighters[owner].y = 50.0;
                }
                game.hitstop = 3;
                game.step(inputs(owner, edge(id, facing)));
                assert_eq!(game.fighters[owner].buffered_move, Some((id, 6)));
                // A side switch, direction release and facing flip cannot rewrite a queued command.
                game.fighters[1 - owner].x = game.fighters[owner].x - 250.0 * facing;
                game.fighters[owner].facing = -facing;
                game.step([Input::default(); 2]);
                game.step([Input::default(); 2]);
                game.step([Input::default(); 2]);
                assert_eq!(game.fighters[owner].attack.unwrap().id, id);
                assert_eq!(
                    game.fighters[owner].attack.unwrap().level,
                    id.spec().hit_level
                );
                assert!(game.events.iter().any(|event| matches!(event, Event::AttackStarted{player,id:actual} if *player == owner && *actual == id)));
            }
        }
    }
}

#[test]
fn away_socd_down_and_air_command_priority_is_explicit() {
    for facing in [-1.0, 1.0] {
        for kind in [Move::Light, Move::Kick] {
            let neutral = AttackId::from_move(kind, HitLevel::Mid);
            let away = Input {
                left: facing > 0.0,
                right: facing < 0.0,
                ..Input::default()
            };
            assert_eq!(AttackId::resolve(kind, away, false, facing), neutral);
            assert_eq!(
                AttackId::resolve(
                    kind,
                    Input {
                        left: true,
                        right: true,
                        ..Input::default()
                    },
                    false,
                    facing
                ),
                neutral
            );
            assert_eq!(
                AttackId::resolve(
                    kind,
                    Input {
                        left: true,
                        right: true,
                        down: true,
                        ..Input::default()
                    },
                    false,
                    facing
                ),
                AttackId::from_move(kind, HitLevel::Low)
            );
            assert_eq!(
                AttackId::resolve(
                    kind,
                    Input {
                        down: true,
                        left: true,
                        right: true,
                        ..Input::default()
                    },
                    true,
                    facing
                ),
                AttackId::from_move(kind, HitLevel::Overhead)
            );
        }
    }
}

#[test]
fn chord_beats_variants_and_guard_clears_during_hitstop() {
    for owner in 0..2 {
        for facing in [-1.0, 1.0] {
            for air in [false, true] {
                for direction in 0..5 {
                    let mut game = ready(owner, facing);
                    game.fighters[owner].y = if air { 50.0 } else { 0.0 };
                    let command = Input {
                        light: true,
                        kick: true,
                        down: direction == 1,
                        left: direction == 2 || direction == 4,
                        right: direction == 3 || direction == 4,
                        ..Input::default()
                    };
                    game.hitstop = 2;
                    game.step(inputs(owner, command));
                    assert_eq!(
                        game.fighters[owner].buffered_move,
                        Some((AttackId::Throw, 6))
                    );
                    game.step(inputs(
                        owner,
                        Input {
                            guard: true,
                            ..command
                        },
                    ));
                    assert!(game.fighters[owner].buffered_move.is_none());
                    game.step([Input::default(); 2]);
                    assert!(game.fighters[owner].attack.is_none());
                    assert!(!game
                        .events
                        .iter()
                        .any(|e| matches!(e, Event::AttackStarted { .. })));
                }
            }
        }
    }
}

#[test]
fn grounded_edge_stays_grounded_when_jump_begins_same_tick() {
    let mut game = ready(0, 1.0);
    game.step(inputs(
        0,
        Input {
            jump: true,
            light: true,
            ..Input::default()
        },
    ));
    assert!(game.fighters[0].y > 0.0);
    assert_eq!(game.fighters[0].attack.unwrap().id, AttackId::StandPunch);
    let mut air = ready(0, 1.0);
    air.step(inputs(
        0,
        Input {
            jump: true,
            ..Input::default()
        },
    ));
    air.step(inputs(
        0,
        Input {
            light: true,
            ..Input::default()
        },
    ));
    assert_eq!(air.fighters[0].attack.unwrap().id, AttackId::AirPunch);
}

#[test]
fn normal_phase_art_and_authored_collision_remain_synchronized() {
    for id in NORMALS {
        for facing in [-1.0, 1.0] {
            let spec = id.spec();
            let mut fighter = Fighter::new(500.0, facing);
            fighter.y = if spec.stance == AttackStance::Air {
                50.0
            } else {
                0.0
            };
            let mut attack = Attack::new(id.move_kind(), spec.hit_level, 0);
            attack.id = id;
            for tick in 0..=spec.total() {
                attack.tick = tick;
                fighter.attack = Some(attack);
                assert_eq!(
                    fighter.hitbox().is_some(),
                    spec.phase(tick) == AttackPhase::Active,
                    "{id:?}/{tick}"
                );
                if id.family() == MoveFamily::Punch || id == AttackId::ForwardKick {
                    let frame = match spec.phase(tick) {
                        AttackPhase::Startup => 0,
                        AttackPhase::Active => 1,
                        AttackPhase::FollowThrough => 2,
                        AttackPhase::Recovery => 3,
                    };
                    assert_eq!(
                        fighter_pose(&fighter, Phase::Fighting, false, 0),
                        (spec.pose_profile, frame)
                    );
                }
            }
            attack.tick = spec.startup + 1;
            fighter.attack = Some(attack);
            let hit = fighter.hitbox().unwrap();
            fighter.facing = -facing;
            let mirror = fighter.hitbox().unwrap();
            assert!((hit.x + hit.w + mirror.x - 1000.0).abs() < 0.001);
            assert_eq!((hit.y, hit.w, hit.h), (mirror.y, mirror.w, mirror.h));
        }
    }
}

#[test]
fn family_graph_rejects_cycles_and_requires_a_grounded_hit_confirm() {
    let attacks = [
        AttackId::StandPunch,
        AttackId::LowPunch,
        AttackId::ForwardPunch,
        AttackId::StandKick,
        AttackId::LowKick,
        AttackId::ForwardKick,
        AttackId::Heavy,
        AttackId::LowHeavy,
        AttackId::Solar,
        AttackId::SolarClub,
    ];
    for from in attacks {
        for to in attacks {
            for confirmed in [false, true] {
                let mut game = ready(0, 1.0);
                let mut attack = Attack::new(
                    from.move_kind(),
                    from.spec().hit_level,
                    from.spec().startup + 1,
                );
                attack.id = from;
                attack.connected = confirmed;
                attack.confirmed_at = confirmed.then_some(attack.tick);
                game.fighters[0].attack = Some(attack);
                game.fighters[0].hit_confirmed = confirmed;
                game.fighters[0].buffered_move = Some((to, 6));
                game.step([Input::default(); 2]);
                let expected = confirmed && from.can_cancel_into(to);
                assert_eq!(
                    game.fighters[0].attack.unwrap().id,
                    if expected { to } else { from },
                    "{from:?}->{to:?}/{confirmed}"
                );
                if from.family() == to.family() {
                    assert!(!expected);
                }
            }
        }
    }
    for from in [AttackId::AirPunch, AttackId::AirKick] {
        for to in NORMALS {
            assert!(!from.can_cancel_into(to));
            let mut game = ready(0, 1.0);
            let mut attack = Attack::new(
                from.move_kind(),
                HitLevel::Overhead,
                from.spec().startup + 1,
            );
            attack.id = from;
            attack.connected = true;
            attack.confirmed_at = Some(attack.tick);
            game.fighters[0].attack = Some(attack);
            game.fighters[0].hit_confirmed = true;
            game.fighters[0].buffered_move = Some((to, 6));
            game.step([Input::default(); 2]);
            assert_eq!(
                game.fighters[0].attack.unwrap().id,
                from,
                "landing must not grant an air cancel"
            );
        }
    }
}

#[test]
fn landing_keeps_air_recovery_and_identity_until_its_end() {
    for id in [AttackId::AirPunch, AttackId::AirKick] {
        for owner in 0..2 {
            for facing in [-1.0, 1.0] {
                let mut game = ready(owner, facing);
                game.fighters[owner].y = 0.1;
                game.fighters[owner].vy = -2.0;
                game.step(inputs(owner, edge(id, facing)));
                assert_eq!(game.fighters[owner].y, 0.0);
                assert_eq!(game.fighters[owner].landing, 6);
                assert_eq!(game.fighters[owner].attack.unwrap().id, id);
                for _ in 1..id.spec().recovery - 1 {
                    game.step([Input::default(); 2]);
                    assert_eq!(game.fighters[owner].attack.unwrap().id, id);
                }
                game.step([Input::default(); 2]);
                assert!(game.fighters[owner].attack.is_none());
            }
        }
    }
}

#[test]
fn scaling_candidate_is_isolated_and_snapshotted() {
    let mut baseline = ready(0, 1.0);
    assert_eq!(baseline.combo_scaling, ComboScaling::Baseline);
    let mut candidate = baseline.clone();
    candidate.combo_scaling = ComboScaling::ExtendedRounds;
    assert_ne!(Snapshot::capture(&baseline), Snapshot::capture(&candidate));
    assert_eq!(
        Snapshot::capture(&candidate).restore().combo_scaling,
        ComboScaling::ExtendedRounds
    );
    for game in [&mut baseline, &mut candidate] {
        for kind in [Move::Kick, Move::Heavy, Move::SolarClub] {
            game.resolve_hit(0, kind, HitLevel::Mid, 300.0);
        }
        assert_eq!(
            game.fighters[1].hp,
            MAX_HP
                - if game.combo_scaling == ComboScaling::Baseline {
                    376
                } else {
                    312
                }
        );
        assert_eq!(game.fighters[0].energy, MAX_METER);
    }
    for kind in [
        Move::Light,
        Move::Kick,
        Move::Heavy,
        Move::Solar,
        Move::SolarClub,
        Move::Throw,
    ] {
        assert_eq!(
            ComboScaling::ExtendedRounds.damage(kind.damage(), 1),
            kind.damage()
        );
    }
}

#[test]
fn snapshot_replays_latched_commands_across_hitstop_and_side_switch() {
    for owner in 0..2 {
        for facing in [-1.0, 1.0] {
            for id in NORMALS {
                let mut original = ready(owner, facing);
                original.hitstop = 4;
                if id.spec().stance == AttackStance::Air {
                    original.fighters[owner].y = 40.0;
                }
                original.step(inputs(owner, edge(id, facing)));
                original.fighters[1 - owner].x = original.fighters[owner].x - 250.0 * facing;
                let snapshot = Snapshot::capture(&original);
                let frames = (0..75)
                    .map(|offset| RecordedFrame {
                        tick: original.tick + offset,
                        inputs: [Input::default(); 2],
                    })
                    .collect::<Vec<_>>();
                for frame in &frames {
                    original.step(frame.inputs);
                }
                let restored = replay(&snapshot, &frames).unwrap();
                assert_eq!(
                    Snapshot::capture(&original),
                    Snapshot::capture(&restored),
                    "{id:?}/{owner}/{facing}"
                );
            }
        }
    }
}

#[test]
fn punch_variant_cycling_only_allows_the_confirmed_neutral_second_jab() {
    for guarded in [false, true] {
        let mut game = ready(0, 1.0);
        game.fighters[1].x = game.fighters[0].x + 70.0;
        for tick in 0..10_000 {
            if game.phase != Phase::Fighting {
                game = ready(0, 1.0);
                game.fighters[1].x = game.fighters[0].x + 70.0;
            }
            let id = [
                AttackId::StandPunch,
                AttackId::LowPunch,
                AttackId::ForwardPunch,
            ][tick % 3];
            let before = game.fighters[0].attack;
            let was_frozen = game.hitstop > 0;
            game.step([
                edge(id, 1.0),
                Input {
                    guard: guarded,
                    down: tick % 3 == 1,
                    ..Input::default()
                },
            ]);
            if let Some(old) = before {
                if game.phase == Phase::Fighting
                    && old.kind == Move::Light
                    && old.tick + 1 < old.spec().total()
                {
                    let current = game.fighters[0].attack.unwrap();
                    if old.id == AttackId::StandPunch && current.id == AttackId::FollowPunch {
                        assert!(old.confirmed_at.is_some());
                        assert!(!was_frozen);
                        assert_eq!(current.tick, 1);
                    } else {
                        assert_eq!(current.id, old.id);
                        assert_eq!(current.tick, old.tick + u16::from(!was_frozen));
                    }
                }
            }
            assert!(game
                .fighters
                .iter()
                .all(|f| f.x.is_finite() && f.y.is_finite() && f.hp >= 0 && f.hp <= MAX_HP));
            assert!(
                game.combos[0].hits <= 2,
                "variant cycling cannot extend beyond the confirmed second jab"
            );
        }
    }
}

#[test]
fn every_normal_contacts_once_and_obeys_guard_height_at_center_and_walls() {
    for id in NORMALS {
        for owner in 0..2 {
            for facing in [-1.0, 1.0] {
                for placement in 0..3 {
                    for blocked in [false, true] {
                        let mut game = ready(owner, facing);
                        let target = 1 - owner;
                        match placement {
                            1 => {
                                game.fighters[target].x = if facing > 0.0 {
                                    ARENA_RIGHT
                                } else {
                                    ARENA_LEFT
                                };
                                game.fighters[owner].x = game.fighters[target].x - 70.0 * facing;
                            }
                            2 => {
                                game.fighters[owner].x = if facing > 0.0 {
                                    ARENA_LEFT
                                } else {
                                    ARENA_RIGHT
                                };
                                game.fighters[target].x = game.fighters[owner].x + 70.0 * facing;
                            }
                            _ => game.fighters[target].x = game.fighters[owner].x + 70.0 * facing,
                        }
                        if id.spec().stance == AttackStance::Air {
                            game.fighters[owner].y = 20.0;
                            game.fighters[owner].vy = 0.0;
                        }
                        let mut events = Vec::new();
                        for tick in 0..id.spec().total() + 20 {
                            let mut input = inputs(
                                owner,
                                if tick == 0 {
                                    edge(id, facing)
                                } else {
                                    Input::default()
                                },
                            );
                            input[target] = Input {
                                guard: blocked,
                                down: blocked && id.spec().hit_level == HitLevel::Low,
                                ..Input::default()
                            };
                            game.step(input);
                            events.extend(game.events.iter().copied());
                        }
                        let hits=events.iter().filter(|e|matches!(e,Event::Hit{attacker,attack_id,..}if *attacker==owner&&*attack_id==id)).collect::<Vec<_>>();
                        assert_eq!(
                            hits.len(),
                            1,
                            "{id:?}/{owner}/{facing}/{placement}/{blocked}"
                        );
                        assert!(
                            matches!(hits[0],Event::Hit{blocked:actual,damage,..}if *actual==blocked&&*damage==if blocked{0}else{id.spec().damage})
                        );
                        assert_eq!(
                            game.fighters[target].hp,
                            MAX_HP - if blocked { 0 } else { id.spec().damage }
                        );
                        assert!(game.fighters[owner].attack.is_none());
                    }
                }
            }
        }
    }
}

#[test]
fn matched_normal_contacts_trade_once_without_erasing_the_other_hit() {
    for id in NORMALS {
        for mirrored in [false, true] {
            let facing = if mirrored { -1.0 } else { 1.0 };
            let mut game = ready(0, facing);
            game.fighters[1].x = game.fighters[0].x
                + if id == AttackId::ForwardKick {
                    100.0
                } else {
                    70.0
                } * facing;
            if id.spec().stance == AttackStance::Air {
                for f in &mut game.fighters {
                    f.y = 20.0;
                    f.vy = 0.0;
                }
            }
            let mut hits = [0; 2];
            for tick in 0..id.spec().total() + 20 {
                game.step(if tick == 0 {
                    [edge(id, facing), edge(id, -facing)]
                } else {
                    [Input::default(); 2]
                });
                for event in &game.events {
                    if let Event::Hit {
                        attacker,
                        attack_id,
                        ..
                    } = event
                    {
                        assert_eq!(*attack_id, id);
                        hits[*attacker] += 1;
                    }
                }
            }
            assert_eq!(hits, [1, 1], "{id:?}/{mirrored}");
            assert_eq!(
                game.fighters.each_ref().map(|f| f.hp),
                [MAX_HP - id.spec().damage; 2]
            );
        }
    }
}
