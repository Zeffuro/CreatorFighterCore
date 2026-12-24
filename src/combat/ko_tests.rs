use super::*;
use crate::replay::Snapshot;

fn lethal(attacker: usize, required: u8, prior_wins: u8, airborne: bool) -> Match {
    let mut game = Match::with_rules(MatchRules {
        round_seconds: 30,
        wins_required: required,
    });
    game.phase = Phase::Fighting;
    game.wins[attacker] = prior_wins;
    game.fighters[0].x = 400.0;
    game.fighters[1].x = 470.0;
    if airborne {
        for fighter in &mut game.fighters {
            fighter.y = 170.0;
            fighter.vy = 6.0;
        }
    }
    game.fighters[1 - attacker].hp = Move::Light.damage();
    let mut inputs = [Input::default(); 2];
    inputs[attacker].light = true;
    press_to_contact(&mut game, Move::Light, inputs);
    assert_eq!(game.fighters[1 - attacker].hp, 0);
    game
}

#[test]
fn lethal_impact_strength_follows_actual_match_rules_and_freezes_poses() {
    for required in 1..=3 {
        for prior in 0..required {
            for attacker in [0, 1] {
                let mut game = lethal(attacker, required, prior, true);
                let match_end = prior + 1 == required;
                let result_ticks = if match_end {
                    Match::MATCH_RESULT_TICKS
                } else {
                    Match::ROUND_RESULT_TICKS
                };
                let pause = if match_end { 12 } else { 10 };
                let duration = if match_end { 60 } else { 36 };
                let interval = if match_end { 3 } else { 2 };
                assert_eq!(game.hitstop, pause);
                assert_eq!(game.ko_slowdown, duration);
                assert_eq!(game.events.iter().filter(|event|
                    matches!(event, Event::Knockout { match_end: actual } if *actual == match_end)
                ).count(), 1);
                assert_eq!(
                    game.events
                        .iter()
                        .filter(|event| matches!(event, Event::RoundOver))
                        .count(),
                    1
                );
                let time = game.time_left;
                let fighters = game.fighters.clone();
                for elapsed in 1..=pause {
                    game.step(
                        [Input {
                            light: true,
                            jump: true,
                            ..Input::default()
                        }; 2],
                    );
                    assert_eq!(game.hitstop, pause - elapsed);
                    assert_eq!(game.ko_slowdown, duration);
                    assert_eq!(game.fighters, fighters);
                    assert_eq!(
                        game.phase,
                        Phase::RoundEnd {
                            ticks: result_ticks - elapsed,
                            winner: Some(attacker)
                        }
                    );
                    assert_eq!(
                        fighter_pose(
                            &game.fighters[1 - attacker],
                            game.phase,
                            attacker == 0,
                            game.tick
                        ),
                        ("knockdown", 0)
                    );
                    assert_eq!(
                        fighter_pose(
                            &game.fighters[attacker],
                            game.phase,
                            attacker == 1,
                            game.tick
                        ),
                        ("win", 0)
                    );
                    assert!(game.events.is_empty());
                }
                for remaining in (1..=duration).rev() {
                    let before = game.fighters[attacker].animation_tick;
                    game.step([Input::default(); 2]);
                    assert_eq!(game.ko_slowdown, remaining - 1);
                    assert_eq!(
                        game.fighters[attacker].animation_tick - before,
                        u16::from(remaining % interval == 0)
                    );
                    assert_eq!(game.time_left, time);
                    assert_eq!(game.wins[attacker], prior + 1);
                    assert!(game.events.is_empty());
                }
                assert_eq!(game.fighters[attacker].animation_tick, duration / interval);
                assert_eq!(
                    game.phase,
                    Phase::RoundEnd {
                        ticks: result_ticks - pause - duration,
                        winner: Some(attacker)
                    }
                );
            }
        }
    }
}

#[test]
fn high_airborne_ko_settles_across_match_end_and_restores_every_cadence_tick() {
    for attacker in [0, 1] {
        let mut game = lethal(attacker, 1, 0, true);
        for fighter in &mut game.fighters {
            fighter.y = 340.0;
            fighter.vy = 11.6;
        }
        let mut restored = Snapshot::capture(&game).restore();
        let hp = game.fighters.each_ref().map(|f| f.hp);
        let time = game.time_left;
        let wins = game.wins;
        for elapsed in 1..=230 {
            let input = [Input {
                light: true,
                special2: true,
                jump: true,
                ..Input::default()
            }; 2];
            game.step(input);
            restored.step(input);
            assert_eq!(Snapshot::capture(&game), Snapshot::capture(&restored));
            assert_eq!(game.fighters.each_ref().map(|f| f.hp), hp);
            assert_eq!(game.wins, wins);
            assert_eq!(game.time_left, time);
            assert_eq!(game.round, 1);
            assert!(game.events.is_empty());
            if elapsed == 120 {
                assert_eq!(game.phase, Phase::MatchEnd { winner: attacker });
                assert!(game.fighters.iter().any(|f| f.y > 0.0));
            }
        }
        assert!(game
            .fighters
            .iter()
            .all(|f| f.y == 0.0 && f.vy == 0.0 && f.vx == 0.0 && f.attack.is_none()));
        assert_eq!(game.ko_slowdown, 0);
        game.fighters[1 - attacker].animation_tick = u16::MAX;
        game.step([Input::default(); 2]);
        assert_eq!(
            fighter_pose(
                &game.fighters[1 - attacker],
                game.phase,
                attacker == 0,
                game.tick
            ),
            ("knockdown", 3)
        );
    }
}

#[test]
fn round_ko_resets_cadence_but_timeout_and_nonlethal_hits_never_start_it() {
    let mut round = lethal(0, 2, 0, false);
    for _ in 0..Match::ROUND_RESULT_TICKS {
        round.step([Input::default(); 2]);
    }
    assert_eq!(round.round, 2);
    assert_eq!(round.ko_slowdown, 0);
    assert_eq!(round.hitstop, 0);
    assert!(round.fighters.iter().all(|f| f.hp == MAX_HP));
    for required in 1..=3 {
        let mut timeout = Match::with_rules(MatchRules {
            round_seconds: 30,
            wins_required: required,
        });
        timeout.phase = Phase::Fighting;
        timeout.wins[0] = required - 1;
        timeout.time_left = 1;
        timeout.fighters[1].hp -= 1;
        timeout.step([Input::default(); 2]);
        assert_eq!(timeout.ko_slowdown, 0);
        assert_eq!(timeout.hitstop, 0);
        assert_eq!(timeout.events, [Event::RoundOver]);
    }
    let mut ordinary = Match::new();
    ordinary.phase = Phase::Fighting;
    ordinary.fighters[1].x = ordinary.fighters[0].x + 70.0;
    ordinary.step([
        Input {
            heavy: true,
            ..Input::default()
        },
        Input::default(),
    ]);
    for _ in 0..Move::Heavy.startup() {
        ordinary.step([Input::default(); 2]);
    }
    assert_eq!(ordinary.ko_slowdown, 0);
    assert_eq!(ordinary.hitstop, Move::Heavy.hitstop(false));
    assert!(!ordinary
        .events
        .iter()
        .any(|event| matches!(event, Event::Knockout { .. })));
    assert_eq!(
        fighter_pose(&ordinary.fighters[0], ordinary.phase, false, ordinary.tick),
        ("heavy_impact", 3)
    );
    for _ in 0..ordinary.hitstop {
        ordinary.step([Input::default(); 2]);
    }
    ordinary.step([Input::default(); 2]);
    assert_eq!(
        ordinary.fighters[0].attack.unwrap().tick,
        Move::Heavy.startup() + 2
    );
    assert_eq!(
        fighter_pose(&ordinary.fighters[0], ordinary.phase, false, ordinary.tick),
        ("heavy_impact", 3)
    );
}
