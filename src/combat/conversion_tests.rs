use super::*;
use crate::replay::{predicted_input, replay, RecordedFrame, Snapshot};

fn command(id: AttackId, facing: f32) -> Input {
    Input {
        light: id.family() == MoveFamily::Punch,
        kick: id.family() == MoveFamily::Kick,
        heavy: id.family() == MoveFamily::Heavy,
        special: id == AttackId::Solar,
        special2: id == AttackId::SolarClub,
        down: id.spec().stance == AttackStance::Low,
        right: matches!(id, AttackId::ForwardPunch | AttackId::ForwardKick) && facing > 0.0,
        left: matches!(id, AttackId::ForwardPunch | AttackId::ForwardKick) && facing < 0.0,
        ..Input::default()
    }
}

fn fixture(characters: [CharacterId; 2], player: usize, facing: f32, placement: usize) -> Match {
    let mut game = Match::with_fighters(MatchRules::default(), characters);
    game.phase = Phase::Fighting;
    let left = match placement {
        0 => ARENA_LEFT,
        1 => 400.0,
        _ => ARENA_RIGHT - 70.0,
    };
    game.fighters[player].x = if facing > 0.0 { left } else { left + 70.0 };
    game.fighters[1 - player].x = if facing > 0.0 { left + 70.0 } else { left };
    game.fighters[player].facing = facing;
    game.fighters[1 - player].facing = -facing;
    game
}

fn route(
    game: &mut Match,
    player: usize,
    moves: &[AttackId],
    delay: u16,
) -> (Vec<u16>, Vec<AttackId>, Option<(f32, u16)>) {
    let facing = game.fighters[player].facing;
    let mut next = 0;
    let mut pending = Some(0);
    let mut hits = Vec::new();
    let mut starts = Vec::new();
    let mut closest_miss: Option<(f32, u16)> = None;
    for _ in 0..260 {
        let mut inputs = [Input::default(); 2];
        inputs[1 - player].guard = !hits.is_empty();
        inputs[1 - player].down = next > 0 && moves[next - 1].spec().stance == AttackStance::Low;
        if next < moves.len() {
            match pending {
                Some(0) => {
                    inputs[player] = command(moves[next], facing);
                    next += 1;
                    pending = None;
                }
                Some(remaining) if game.hitstop == 0 => pending = Some(remaining - 1),
                _ => {}
            }
        }
        game.step(inputs);
        for event in &game.events {
            match *event {
                Event::AttackStarted { player: owner, id } if owner == player => starts.push(id),
                Event::Hit {
                    attacker,
                    blocked: false,
                    combo_hit,
                    ..
                } if attacker == player => {
                    hits.push(combo_hit);
                    if next < moves.len() {
                        pending = Some(delay);
                    }
                }
                _ => {}
            }
        }
        if game.fighters[player]
            .attack
            .is_some_and(|attack| attack.id == AttackId::SolarClub && !attack.connected)
        {
            if let Some(hit) = game.fighters[player].hitbox() {
                for hurt in game.fighters[1 - player].hurtboxes() {
                    if hit.y < hurt.y + hurt.h && hit.y + hit.h > hurt.y {
                        let clearance = (hurt.x - hit.x - hit.w)
                            .max(hit.x - hurt.x - hurt.w)
                            .max(0.0);
                        if closest_miss.is_none_or(|(previous, _)| clearance <= previous) {
                            closest_miss = Some((clearance, game.fighters[1 - player].stun));
                        }
                    }
                }
            }
        }
    }
    (hits, starts, closest_miss)
}

fn starter(game: &mut Match, player: usize) {
    let mut inputs = [Input::default(); 2];
    inputs[player].light = true;
    game.step(inputs);
    for _ in 0..AttackId::StandPunch.spec().startup {
        game.step([Input::default(); 2]);
    }
    assert!(game.hitstop > 0);
    assert_eq!(game.combos[player].hits, 1);
}

#[test]
fn confirmed_two_jabs_convert_to_kick_heavy_and_either_meter_finisher() {
    for attacker in [CharacterId::Striker, CharacterId::Powerhouse] {
        for victim in [CharacterId::Striker, CharacterId::Powerhouse] {
            for player in 0..2 {
                for facing in [-1.0, 1.0] {
                    for placement in 0..3 {
                        for delay in [0, 3, 6] {
                            for finisher in [AttackId::Solar, AttackId::SolarClub] {
                                // Late headbutt outcomes have their own spacing regression below.
                                if finisher == AttackId::SolarClub && delay == 6 {
                                    continue;
                                }
                                let moves = [
                                    AttackId::StandPunch,
                                    AttackId::FollowPunch,
                                    AttackId::StandKick,
                                    AttackId::Heavy,
                                    finisher,
                                ];
                                let mut characters = [victim; 2];
                                characters[player] = attacker;
                                let mut game = fixture(characters, player, facing, placement);
                                let (hits, starts, _) = route(&mut game, player, &moves, delay);
                                assert_eq!(starts, moves, "{attacker:?}/{victim:?}/{player}/{facing}/{placement}/{delay}/{finisher:?}");
                                assert_eq!(hits, [1,2,3,4,5], "{attacker:?}/{victim:?}/{player}/{facing}/{placement}/{delay}/{finisher:?}");
                                let damage = if finisher == AttackId::SolarClub {
                                    343
                                } else {
                                    323
                                };
                                assert_eq!(game.fighters[1 - player].hp, MAX_HP - damage);
                                assert!(game.fighters[player].energy < 70.0);
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn late_headbutt_confirm_preserves_the_final_geometry_miss_instead_of_inventing_a_fifth_hit() {
    let moves = [
        AttackId::StandPunch,
        AttackId::FollowPunch,
        AttackId::StandKick,
        AttackId::Heavy,
        AttackId::SolarClub,
    ];
    for attacker in [CharacterId::Striker, CharacterId::Powerhouse] {
        for victim in [CharacterId::Striker, CharacterId::Powerhouse] {
            for player in 0..2 {
                for facing in [-1.0, 1.0] {
                    for placement in 0..3 {
                        let mut characters = [victim; 2];
                        characters[player] = attacker;
                        let mut game = fixture(characters, player, facing, placement);
                        let (hits, starts, closest_miss) = route(&mut game, player, &moves, 6);
                        assert_eq!(starts, moves);
                        let misses =
                            attacker == CharacterId::Powerhouse && victim == CharacterId::Striker;
                        assert_eq!(
                            hits,
                            if misses {
                                vec![1, 2, 3, 4]
                            } else {
                                vec![1, 2, 3, 4, 5]
                            },
                            "{attacker:?}/{victim:?}/{player}/{facing}/{placement}"
                        );
                        assert_eq!(
                            game.fighters[1 - player].hp,
                            MAX_HP - if misses { 233 } else { 343 }
                        );
                        assert!(game.fighters[player].energy < 50.0);
                        if misses {
                            let (clearance, stun) = closest_miss.expect("active headbutt miss");
                            assert!(clearance > 0.0 && clearance < 0.1);
                            assert!(stun > 0, "The miss is geometry, not recovered guard");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn existing_shortcut_low_and_forward_routes_keep_continuity_but_direct_punch_heavy_has_a_gap() {
    let routes: &[&[AttackId]] = &[
        &[
            AttackId::StandPunch,
            AttackId::StandKick,
            AttackId::Heavy,
            AttackId::SolarClub,
        ],
        &[
            AttackId::LowPunch,
            AttackId::LowKick,
            AttackId::LowHeavy,
            AttackId::SolarClub,
        ],
        &[AttackId::ForwardPunch, AttackId::Heavy, AttackId::SolarClub],
    ];
    for character in [CharacterId::Striker, CharacterId::Powerhouse] {
        for victim in [CharacterId::Striker, CharacterId::Powerhouse] {
            for player in 0..2 {
                for facing in [-1.0, 1.0] {
                    for placement in 0..3 {
                        let mut characters = [victim; 2];
                        characters[player] = character;
                        for moves in routes {
                            for delay in [0, 3, 6] {
                                let mut game = fixture(characters, player, facing, placement);
                                let (hits, starts, _) = route(&mut game, player, moves, delay);
                                assert_eq!(starts, *moves);
                                assert_eq!(
                                    hits,
                                    (1..=moves.len() as u16).collect::<Vec<_>>(),
                                    "{character:?}/{victim:?}/{moves:?}/{delay}"
                                );
                            }
                        }
                        let mut game = fixture(characters, player, facing, placement);
                        let (hits, _, _) = route(
                            &mut game,
                            player,
                            &[AttackId::StandPunch, AttackId::Heavy],
                            0,
                        );
                        assert_eq!(hits, [1]);
                        assert_eq!(game.fighters[1 - player].hp, MAX_HP - 45);
                    }
                }
            }
        }
    }
}

#[test]
fn follow_punch_requires_a_fresh_confirmed_neutral_edge_and_cannot_be_a_third_jab() {
    for character in [CharacterId::Striker, CharacterId::Powerhouse] {
        for player in 0..2 {
            let mut game = fixture([character; 2], player, 1.0, 1);
            starter(&mut game, player);
            let mut inputs = [Input::default(); 2];
            inputs[player].light = true;
            game.step(inputs);
            while game.hitstop > 0 {
                game.step([Input::default(); 2]);
            }
            game.step([Input::default(); 2]);
            assert_eq!(
                game.fighters[player].attack.unwrap().id,
                AttackId::FollowPunch
            );
            assert_eq!(
                fighter_pose(&game.fighters[player], game.phase, player == 1, game.tick),
                ("follow_punch", 0)
            );
            for _ in 0..12 {
                if game.combos[player].hits == 2 {
                    break;
                }
                game.step([Input::default(); 2]);
            }
            assert_eq!(game.combos[player].hits, 2);
            game.step(inputs);
            let held = inputs.map(predicted_input);
            let mut starts = 0;
            for _ in 0..70 {
                game.step(held);
                starts += game
                    .events
                    .iter()
                    .filter(|event| matches!(event, Event::AttackStarted { .. }))
                    .count();
            }
            assert_eq!(starts, 0);
            assert_eq!(game.combos[player].hits, 2);
            assert!(game.fighters[player].attack.is_none());

            for mode in 0..3 {
                let mut game = fixture([character; 2], player, 1.0, 1);
                if mode == 0 {
                    game.fighters[1 - player].x = 850.0;
                }
                let mut inputs = [Input::default(); 2];
                inputs[player].light = true;
                inputs[1 - player].guard = mode == 1;
                game.step(inputs);
                game.step(inputs);
                let mut follows = 0;
                for _ in 0..65 {
                    inputs[player].clear_edges();
                    game.step(inputs);
                    follows += game
                        .events
                        .iter()
                        .filter(|event| {
                            matches!(
                                event,
                                Event::AttackStarted {
                                    id: AttackId::FollowPunch,
                                    ..
                                }
                            )
                        })
                        .count();
                }
                assert_eq!(follows, 0, "whiff/block/preconfirm buffer");
            }
        }
    }
    assert!(!AttackId::FollowPunch.can_cancel_into(AttackId::StandPunch));
    assert!(!AttackId::LowPunch.can_cancel_into(AttackId::FollowPunch));
    assert!(!AttackId::AirPunch.can_cancel_into(AttackId::FollowPunch));
}

#[test]
fn late_confirm_cannot_rescue_a_recovered_victim_or_create_a_delayed_standalone_follow() {
    for character in [CharacterId::Striker, CharacterId::Powerhouse] {
        let mut game = fixture([character; 2], 0, 1.0, 1);
        starter(&mut game, 0);
        while game.hitstop > 0 {
            game.step([Input::default(); 2]);
        }
        for _ in 0..18 {
            game.step([Input::default(); 2]);
        }
        let mut follows = 0;
        for tick in 0..60 {
            game.step([
                Input {
                    light: tick == 0,
                    ..Input::default()
                },
                Input {
                    guard: true,
                    ..Input::default()
                },
            ]);
            follows += game
                .events
                .iter()
                .filter(|event| {
                    matches!(
                        event,
                        Event::AttackStarted {
                            id: AttackId::FollowPunch,
                            ..
                        }
                    )
                })
                .count();
        }
        assert_eq!(follows, 0);
        assert_eq!(game.fighters[1].hp, MAX_HP - 45);
    }
}

#[test]
fn snapshots_replay_the_latched_second_jab_and_air_landing_never_enters_the_ground_chain() {
    for character in [CharacterId::Striker, CharacterId::Powerhouse] {
        let mut game = fixture([character; 2], 0, 1.0, 1);
        starter(&mut game, 0);
        game.step([
            Input {
                light: true,
                ..Input::default()
            },
            Input::default(),
        ]);
        let snapshot = Snapshot::capture(&game);
        let frames = (game.tick..game.tick + 90)
            .map(|tick| RecordedFrame {
                tick,
                inputs: [Input::default(); 2],
            })
            .collect::<Vec<_>>();
        let replayed = replay(&snapshot, &frames).unwrap();
        for frame in &frames {
            game.step(frame.inputs);
        }
        assert_eq!(Snapshot::capture(&game), Snapshot::capture(&replayed));
        assert_eq!(game.combos[0].hits, 2);
        for player in 0..2 {
            for facing in [-1.0, 1.0] {
                for placement in 0..3 {
                    let mut air = fixture([character; 2], player, facing, placement);
                    air.fighters[player].y = 0.1;
                    air.fighters[player].vy = -1.0;
                    let mut inputs = [Input::default(); 2];
                    inputs[player].light = true;
                    air.step(inputs);
                    let attack = air.fighters[player].attack.unwrap();
                    assert_eq!(attack.id, AttackId::AirPunch);
                    assert_eq!(attack.spec().phase(attack.tick), AttackPhase::Recovery);
                    assert!(air.fighters[player].hitbox().is_none());
                    assert_eq!(air.fighters[1 - player].hp, MAX_HP);
                }
            }
        }
    }
}

#[test]
fn first_hit_and_guard_keep_their_original_impulses_and_conversion_cannot_restore_expired_stun() {
    for character in [CharacterId::Striker, CharacterId::Powerhouse] {
        for (id, impulse) in [
            (AttackId::StandPunch, 2.5),
            (AttackId::StandKick, 5.0),
            (AttackId::Heavy, 8.4),
        ] {
            for guard in [false, true] {
                let mut game = fixture([character; 2], 0, 1.0, 1);
                let mut contact = false;
                for tick in 0..80 {
                    game.step([
                        if tick == 0 {
                            command(id, 1.0)
                        } else {
                            Input::default()
                        },
                        Input {
                            guard,
                            ..Input::default()
                        },
                    ]);
                    if game
                        .events
                        .iter()
                        .any(|event| matches!(event, Event::Hit { .. }))
                    {
                        assert!(
                            (game.fighters[1].vx - if guard { 1.3 } else { impulse }).abs() < 0.001
                        );
                        assert_eq!(
                            game.fighters[1].hp,
                            MAX_HP - if guard { 0 } else { id.spec().damage }
                        );
                        contact = true;
                        break;
                    }
                }
                assert!(contact);
            }
        }
        let mut game = fixture([character; 2], 0, 1.0, 1);
        starter(&mut game, 0);
        while game.hitstop > 0 {
            game.step([Input::default(); 2]);
        }
        game.fighters[1].stun = 1;
        game.step([
            Input {
                kick: true,
                ..Input::default()
            },
            Input {
                guard: true,
                ..Input::default()
            },
        ]);
        assert_eq!(game.fighters[0].attack.unwrap().id, AttackId::StandKick);
        assert_eq!(game.fighters[1].stun, 0);
        for _ in 0..40 {
            game.step([
                Input::default(),
                Input {
                    guard: true,
                    ..Input::default()
                },
            ]);
        }
        assert_eq!(game.fighters[1].hp, MAX_HP - 45);
        assert_eq!(game.combos[0].hits, 1);
    }
}

#[test]
fn repeated_light_edges_can_confirm_two_hits_but_cannot_keep_a_guarding_victim_in_a_string() {
    for character in [CharacterId::Striker, CharacterId::Powerhouse] {
        let mut game = fixture([character; 2], 0, 1.0, 1);
        starter(&mut game, 0);
        let mut largest = 1;
        let mut follow_starts = 0;
        let mut defender_recovered = false;
        for _ in 0..200 {
            game.step([
                Input {
                    light: true,
                    ..Input::default()
                },
                Input {
                    guard: true,
                    ..Input::default()
                },
            ]);
            largest = largest.max(game.combos[0].hits);
            defender_recovered |= game.fighters[1].stun == 0 && game.hitstop == 0;
            follow_starts += game
                .events
                .iter()
                .filter(|event| {
                    matches!(
                        event,
                        Event::AttackStarted {
                            id: AttackId::FollowPunch,
                            ..
                        }
                    )
                })
                .count();
        }
        assert_eq!(largest, 2);
        assert_eq!(follow_starts, 1);
        assert!(defender_recovered);
        assert_eq!(game.fighters[1].hp, MAX_HP - 85);
    }
}
