use super::*;
use crate::replay::{replay, RecordedFrame, Snapshot};

fn match_for(player: usize, facing: f32, placement: usize, victim: CharacterId) -> Match {
    let mut characters = [victim; 2];
    characters[player] = CharacterId::Powerhouse;
    let mut game = Match::with_fighters(MatchRules::default(), characters);
    game.phase = Phase::Fighting;
    let left = match placement {
        0 => ARENA_LEFT,
        1 => 400.0,
        _ => ARENA_RIGHT - 48.0,
    };
    let attacker = if facing > 0.0 { left } else { left + 48.0 };
    game.fighters[player].x = attacker;
    game.fighters[player].facing = facing;
    game.fighters[1 - player].x = attacker + 48.0 * facing;
    game.fighters[1 - player].facing = -facing;
    game
}

fn capture(game: &mut Match, player: usize) {
    for tick in 0..=Move::Throw.startup() {
        let mut inputs = [Input::default(); 2];
        inputs[player].throw = tick == 0;
        game.step(inputs);
    }
    assert_eq!(game.grapple.unwrap().age, 0);
}

#[test]
fn identities_are_explicit_and_survive_round_reset_without_changing_the_default() {
    assert_eq!(
        Match::new(),
        Match::with_fighters(MatchRules::default(), [CharacterId::Striker; 2])
    );
    assert_eq!(
        CharacterId::from_id("powerhouse"),
        Some(CharacterId::Powerhouse)
    );
    assert_eq!(CharacterId::from_id("unknown"), None);
    assert_eq!(CharacterId::Powerhouse.as_str(), "powerhouse");
    for player in 0..2 {
        let mut game = match_for(player, 1.0, 1, CharacterId::Striker);
        let characters = game.fighters.each_ref().map(|fighter| fighter.character);
        game.phase = Phase::RoundEnd {
            ticks: 1,
            winner: None,
        };
        game.step([Input::default(); 2]);
        assert_eq!(
            game.fighters.each_ref().map(|fighter| fighter.character),
            characters
        );
        assert_eq!(
            Snapshot::capture(&game).restore().fighters[player].character,
            CharacterId::Powerhouse
        );
    }
}

#[test]
fn all_powerhouse_attacks_show_their_own_four_phases_and_grounded_air_recovery() {
    for id in [
        AttackId::StandPunch,
        AttackId::FollowPunch,
        AttackId::LowPunch,
        AttackId::ForwardPunch,
        AttackId::AirPunch,
        AttackId::StandKick,
        AttackId::LowKick,
        AttackId::ForwardKick,
        AttackId::AirKick,
        AttackId::Heavy,
        AttackId::LowHeavy,
        AttackId::AirHeavy,
        AttackId::Solar,
        AttackId::SolarClub,
    ] {
        let mut fighter = Fighter::new(400.0, 1.0);
        fighter.character = CharacterId::Powerhouse;
        if id.spec().stance == AttackStance::Air {
            fighter.y = 50.0;
        }
        let spec = id.spec();
        for (tick, frame) in [
            (0, 0),
            (spec.startup + 1, 1),
            (spec.startup + spec.active + 1, 2),
            (spec.total() - 1, 3),
        ] {
            fighter.attack = Some(Attack {
                id,
                kind: id.move_kind(),
                tick,
                connected: false,
                confirmed_at: None,
                level: spec.hit_level,
            });
            assert_eq!(
                fighter_pose(&fighter, Phase::Fighting, false, 0).1,
                frame,
                "{id:?}"
            );
        }
        if spec.stance == AttackStance::Air {
            fighter.y = 0.0;
            assert_eq!(
                fighter_pose(&fighter, Phase::Fighting, false, 0),
                ("jump", 3)
            );
            assert!(fighter.hitbox().is_none());
        }
    }
}

#[test]
fn dumbbell_is_single_bounded_and_replaced_during_recovery_without_repeating_an_edge() {
    for player in 0..2 {
        let mut game = match_for(player, 1.0, 1, CharacterId::Striker);
        game.fighters[player].x = 200.0;
        game.fighters[1 - player].x = 850.0;
        let mut saw_flight = false;
        let mut saw_replacement = false;
        let mut started = 0;
        for tick in 0..90 {
            let mut inputs = [Input::default(); 2];
            inputs[player].special = tick == 0;
            game.step(inputs);
            started+=game.events.iter().filter(|event|matches!(event,Event::AttackStarted {player:owner,id:AttackId::Solar} if *owner==player)).count();
            assert!(
                game.projectiles
                    .iter()
                    .filter(|projectile| projectile.owner == player)
                    .count()
                    <= 1
            );
            if game.fighters[player].dumbbell_out {
                saw_flight = true;
                assert!(game
                    .projectiles
                    .iter()
                    .all(|projectile| projectile.life <= 36));
            } else if saw_flight && game.fighters[player].attack.is_some() {
                assert_eq!(
                    fighter_pose(&game.fighters[player], game.phase, player == 1, game.tick),
                    ("solar_impact", 3)
                );
                saw_replacement = true;
            }
        }
        assert!(saw_flight && saw_replacement);
        assert_eq!(started, 1);
        assert!(game.projectiles.is_empty());
        assert!(game.fighters[player].energy < 60.0);
    }
}

#[test]
fn an_existing_dumbbell_rejects_another_commit_without_spending_meter() {
    let mut game = match_for(0, 1.0, 1, CharacterId::Striker);
    game.fighters[1].x = 850.0;
    game.projectiles.push(Projectile {
        owner: 0,
        x: 100.0,
        y: 114.0,
        direction: 1.0,
        life: 20,
    });
    game.step([
        Input {
            special: true,
            ..Input::default()
        },
        Input::default(),
    ]);
    assert_eq!(game.projectiles.len(), 1);
    assert!(game.fighters[0].attack.is_none());
    assert_eq!(game.fighters[0].energy, MAX_METER);
    assert!(!game
        .events
        .iter()
        .any(|event| matches!(event, Event::AttackStarted { .. })));
}

#[test]
fn high_throw_tech_and_fixed_landing_are_identical_in_both_slots_facings_and_walls() {
    for player in 0..2 {
        for facing in [-1.0, 1.0] {
            for placement in 0..3 {
                for victim in [CharacterId::Striker, CharacterId::Powerhouse] {
                    let mut game = match_for(player, facing, placement, victim);
                    capture(&mut game, player);
                    let mut peak = 0.0_f32;
                    let mut releases = 0;
                    for age in 1..=HIGH_THROW_RELEASE_AGE {
                        game.step([Input::default(); 2]);
                        peak = peak.max(game.fighters[1 - player].y);
                        assert!(game
                            .fighters
                            .iter()
                            .all(|fighter| (ARENA_LEFT..=ARENA_RIGHT).contains(&fighter.x)));
                        releases += game
                            .events
                            .iter()
                            .filter(|event| matches!(event, Event::ThrowRelease { .. }))
                            .count();
                        if age < HIGH_THROW_RELEASE_AGE {
                            assert_eq!(game.grapple.unwrap().age, age);
                            assert_eq!(game.fighters[1 - player].hp, MAX_HP);
                        }
                    }
                    assert!(peak > 520.0);
                    assert_eq!(releases, 1);
                    assert!(game.grapple.is_none());
                    assert_eq!(game.fighters[1 - player].y, 0.0);
                    assert_eq!(game.fighters[1 - player].hp, MAX_HP - Move::Throw.damage());
                    assert_eq!(game.fighters[player].facing, facing);
                    assert_eq!(game.combos[player].hits, 1);
                    assert!(game.events.iter().any(|event| matches!(event,
                        Event::ThrowRelease { direction, .. } if *direction == facing)));
                }
            }
        }
    }
}

#[test]
fn high_throw_keeps_the_fresh_tech_window_and_does_not_accept_late_tech() {
    for player in 0..2 {
        for age in 1..=8 {
            let mut game = match_for(player, 1.0, 1, CharacterId::Striker);
            capture(&mut game, player);
            for _ in 1..age {
                game.step([Input::default(); 2]);
            }
            let mut inputs = [Input::default(); 2];
            inputs[1 - player] = Input {
                throw: true,
                guard: true,
                ..Input::default()
            };
            game.step(inputs);
            let teched = game
                .events
                .iter()
                .any(|event| matches!(event, Event::ThrowTech { .. }));
            assert_eq!(teched, age < 8);
            assert_eq!(game.fighters[1 - player].hp, MAX_HP);
        }
    }
}

#[test]
fn every_high_throw_age_restores_exactly_and_interruption_never_deals_landing_damage() {
    for player in 0..2 {
        for age in 0..HIGH_THROW_RELEASE_AGE {
            let mut original = match_for(player, 1.0, 1, CharacterId::Striker);
            capture(&mut original, player);
            for _ in 0..age {
                original.step([Input::default(); 2]);
            }
            let snapshot = Snapshot::capture(&original);
            let frames: Vec<_> = (0..80)
                .map(|offset| RecordedFrame {
                    tick: snapshot.tick() + offset,
                    inputs: [Input::default(); 2],
                })
                .collect();
            let replayed = replay(&snapshot, &frames).unwrap();
            for frame in &frames {
                original.step(frame.inputs);
            }
            assert_eq!(Snapshot::capture(&original), Snapshot::capture(&replayed));
            let mut interrupted = snapshot.restore();
            let source = interrupted.fighters[1 - player].x;
            interrupted.resolve_hit(1 - player, Move::Light, HitLevel::Mid, source);
            while interrupted.hitstop > 0 {
                interrupted.step([Input::default(); 2]);
            }
            interrupted.step([Input::default(); 2]);
            assert!(interrupted.grapple.is_none());
            for _ in 0..100 {
                interrupted.step([Input::default(); 2]);
            }
            assert_eq!(interrupted.fighters[1 - player].hp, MAX_HP);
            assert_eq!(interrupted.fighters[1 - player].y, 0.0);
        }
    }
}

#[test]
fn timeout_at_every_high_throw_age_clears_the_bind_without_damage_or_floating_bodies() {
    for age in 0..HIGH_THROW_RELEASE_AGE {
        let mut game = match_for(0, 1.0, 1, CharacterId::Striker);
        capture(&mut game, 0);
        for _ in 0..age {
            game.step([Input::default(); 2]);
        }
        game.time_left = 1;
        game.step([Input::default(); 2]);
        assert!(matches!(game.phase, Phase::RoundEnd { .. }));
        assert!(game.grapple.is_none());
        assert_eq!(game.fighters[1].hp, MAX_HP);
        for _ in 0..120 {
            game.step([Input::default(); 2]);
        }
        assert_eq!(game.fighters[1].y, 0.0);
    }
}

#[test]
fn powerhouse_throw_recovery_keeps_the_landing_pose() {
    let mut fighter = Fighter::new(400.0, 1.0);
    fighter.character = CharacterId::Powerhouse;
    fighter.attack = Some(Attack {
        id: AttackId::Throw,
        kind: Move::Throw,
        tick: 16,
        connected: true,
        confirmed_at: None,
        level: HitLevel::Mid,
    });
    assert_eq!(
        fighter_pose(&fighter, Phase::Fighting, false, 0),
        ("throw_over_attacker", 3)
    );
}

#[test]
fn powerhouse_intro_restarts_from_zero_for_actual_initial_and_shorter_later_rounds() {
    for player in 0..2 {
        let mut characters = [CharacterId::Striker; 2];
        characters[player] = CharacterId::Powerhouse;
        let mut game = Match::with_fighters(MatchRules::default(), characters);
        game.tick = 90_000;
        for duration in [90_u16, 75] {
            if duration == 75 {
                game.phase = Phase::RoundEnd {
                    ticks: 1,
                    winner: None,
                };
                game.step([Input::default(); 2]);
                assert_eq!(game.round, 2);
            }
            for elapsed in 0..duration {
                assert_eq!(game.phase, Phase::Intro(duration - elapsed));
                assert_eq!(game.fighters[player].animation_tick, elapsed);
                assert_eq!(game.fighters[1 - player].animation_tick, 0);
                assert_eq!(
                    fighter_pose(&game.fighters[player], game.phase, player == 1, game.tick),
                    ("intro", (usize::from(elapsed) / 12).min(3))
                );
                game.step([Input::default(); 2]);
            }
            assert_eq!(game.phase, Phase::Fighting);
            assert_eq!(game.fighters[player].animation_tick, 0);
            assert_eq!(game.fighters[1 - player].animation_tick, 0);
            assert_eq!(game.time_left, game.rules.timer_ticks());
        }
    }
}

#[test]
fn each_powerhouse_owns_one_dumbbell_and_round_spawn_restores_both_equipment_sets() {
    let mut game = Match::with_fighters(MatchRules::default(), [CharacterId::Powerhouse; 2]);
    game.phase = Phase::Fighting;
    game.fighters[0].x = 100.0;
    game.fighters[1].x = 924.0;
    let mut saw_pair = false;
    for tick in 0..80 {
        game.step(
            [Input {
                special: tick == 0,
                ..Input::default()
            }; 2],
        );
        saw_pair |= game.projectiles.len() == 2;
        for player in 0..2 {
            let count = game
                .projectiles
                .iter()
                .filter(|projectile| projectile.owner == player)
                .count();
            assert!(count <= 1);
            assert_eq!(game.fighters[player].dumbbell_out, count == 1);
        }
    }
    assert!(saw_pair);
    assert!(game.projectiles.is_empty());
    assert!(game
        .fighters
        .iter()
        .all(|fighter| !fighter.dumbbell_out && fighter.hp == MAX_HP));
    game.phase = Phase::RoundEnd {
        ticks: 1,
        winner: None,
    };
    game.fighters[0].dumbbell_out = true;
    game.step([Input::default(); 2]);
    assert!(game
        .fighters
        .iter()
        .all(|fighter| fighter.character == CharacterId::Powerhouse && !fighter.dumbbell_out));
}

#[test]
fn lethal_high_throw_lands_once_before_the_round_result_and_interrupted_ko_never_lands() {
    for player in 0..2 {
        for facing in [-1.0, 1.0] {
            for victim in [CharacterId::Striker, CharacterId::Powerhouse] {
                let mut game = match_for(player, facing, 1, victim);
                capture(&mut game, player);
                game.fighters[1 - player].hp = Move::Throw.damage() - 1;
                let mut releases = 0;
                let mut knockouts = 0;
                for age in 1..=HIGH_THROW_RELEASE_AGE + 110 {
                    game.step([Input::default(); 2]);
                    releases += game
                        .events
                        .iter()
                        .filter(|event| matches!(event, Event::ThrowRelease { .. }))
                        .count();
                    knockouts += game
                        .events
                        .iter()
                        .filter(|event| matches!(event, Event::Knockout { .. }))
                        .count();
                    if age < HIGH_THROW_RELEASE_AGE {
                        assert_eq!(game.phase, Phase::Fighting);
                        assert_eq!(game.fighters[1 - player].hp, Move::Throw.damage() - 1);
                    }
                }
                assert_eq!((releases, knockouts), (1, 1));
                assert_eq!(game.fighters[1 - player].hp, 0);
                assert_eq!(game.fighters[1 - player].y, 0.0);
                assert_eq!(game.combos[player].damage, Move::Throw.damage() - 1);
                assert!(game.grapple.is_none());

                for age in 0..HIGH_THROW_RELEASE_AGE {
                    let mut interrupted = match_for(player, facing, 1, victim);
                    capture(&mut interrupted, player);
                    for _ in 0..age {
                        interrupted.step([Input::default(); 2]);
                    }
                    interrupted.fighters[player].hp = Move::Light.damage();
                    let source = interrupted.fighters[1 - player].x;
                    interrupted.resolve_hit(1 - player, Move::Light, HitLevel::Mid, source);
                    for _ in 0..160 {
                        interrupted.step([Input::default(); 2]);
                        assert!(!interrupted
                            .events
                            .iter()
                            .any(|event| matches!(event, Event::ThrowRelease { .. })));
                    }
                    assert_eq!(interrupted.fighters[1 - player].hp, MAX_HP);
                    assert!(interrupted.grapple.is_none());
                    assert!(interrupted
                        .fighters
                        .iter()
                        .all(|fighter| fighter.y == 0.0 && fighter.throw_pose.is_none()));
                }
            }
        }
    }
}

#[test]
fn mixed_throw_lifts_bind_the_actual_victim_collar_and_preserve_hips_at_toss() {
    for attacker in [CharacterId::Striker, CharacterId::Powerhouse] {
        for victim in [CharacterId::Striker, CharacterId::Powerhouse] {
            for player in 0..2 {
                for facing in [-1.0, 1.0] {
                    for placement in 0..3 {
                        let mut game = match_for(player, facing, placement, victim);
                        game.fighters[player].character = attacker;
                        capture(&mut game, player);
                        let toss = if attacker == CharacterId::Powerhouse {
                            HIGH_THROW_TOSS_AGE
                        } else {
                            THROW_TOSS_AGE
                        };
                        let mut before = None;
                        for age in 1..=toss {
                            game.step([Input::default(); 2]);
                            if (THROW_TECH_CHECKS..toss).contains(&age) {
                                let [grip, collar] =
                                    game.grapple_contact_points().expect("attached lift");
                                assert!((grip[0] - collar[0]).abs() < 0.001);
                                assert!(
                                    (grip[1] - collar[1]).abs() < 0.001,
                                    "{attacker:?}/{victim:?}/{age}"
                                );
                            }
                            if age == toss - 1 || age == toss {
                                let frame = fighter_pose(
                                    &game.fighters[1 - player],
                                    game.phase,
                                    player == 0,
                                    game.tick,
                                )
                                .1;
                                let hips = super::throw_motion::hips(victim, frame);
                                let position = [
                                    game.fighters[1 - player].x
                                        + game.fighters[1 - player].facing * hips[0]
                                        - game.fighters[player].x,
                                    game.fighters[1 - player].y + hips[1],
                                ];
                                if let Some(previous) = before {
                                    let previous: [f32; 2] = previous;
                                    assert!((previous[0] - position[0]).abs() < 0.001);
                                    assert!((previous[1] - position[1]).abs() < 0.001);
                                }
                                before = Some(position);
                            }
                        }
                    }
                }
            }
        }
    }
}
