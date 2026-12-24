use super::*;
use crate::replay::Snapshot;

fn guard() -> Input {
    Input {
        guard: true,
        ..Input::default()
    }
}

fn ready(mirrored: bool, corner: bool, gap: f32) -> Match {
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    let direction = if mirrored { -1.0 } else { 1.0 };
    let target_x = if corner {
        if mirrored {
            ARENA_RIGHT
        } else {
            ARENA_LEFT
        }
    } else {
        512.0 - direction * gap * 0.5
    };
    game.fighters[0].x = target_x;
    game.fighters[1].x = target_x + direction * gap;
    for _ in 0..40 {
        game.step([guard(), Input::default()]);
    }
    game.tick = 110;
    game
}

fn start_cpu_throw(game: &mut Match, difficulty: Difficulty) {
    start_cpu_throw_against(game, difficulty, guard());
}

fn start_cpu_throw_against(game: &mut Match, difficulty: Difficulty, defender: Input) {
    for _ in 0..65 {
        let input = game.cpu_input_with_difficulty(difficulty);
        game.step([defender, input]);
        if input.throw {
            assert_eq!(game.fighters[1].attack.unwrap().kind, Move::Throw);
            assert_eq!(game.fighters[1].attack.unwrap().tick, 1);
            assert!(game.grapple.is_none());
            return;
        }
    }
    panic!("CPU never committed to a throw");
}

#[test]
fn fresh_guard_is_not_an_instant_throw_read_and_easy_never_uses_it() {
    for mirrored in [false, true] {
        for difficulty in [Difficulty::Normal, Difficulty::Hard] {
            let threshold = if difficulty == Difficulty::Hard {
                24
            } else {
                36
            };
            let mut game = ready(mirrored, false, 56.0);
            game.fighters[0].guarded_ticks = 0;
            for age in 0..threshold {
                game.tick = 144;
                assert!(!game.cpu_input_with_difficulty(difficulty).throw);
                game.step([guard(), Input::default()]);
                assert_eq!(game.fighters[0].guarded_ticks, age + 1);
            }
            game.tick = 144;
            assert!(game.cpu_input_with_difficulty(difficulty).throw);
            assert!(!game.cpu_input_with_difficulty(Difficulty::Easy).throw);
            game.fighters[0].stun = 3;
            game.fighters[0].blockstun = true;
            assert!(!game.cpu_input_with_difficulty(difficulty).throw);
            game.fighters[0].stun = 0;
            game.fighters[0].blockstun = false;
            game.fighters[0].throw_protection = 1;
            assert!(!game.cpu_input_with_difficulty(difficulty).throw);
        }
    }
}

#[test]
fn sustained_guard_invites_an_approach_then_a_telegraphed_throw() {
    for difficulty in [Difficulty::Normal, Difficulty::Hard] {
        for mirrored in [false, true] {
            for corner in [false, true] {
                let mut game = ready(mirrored, corner, 185.0);
                let approach = game.cpu_input_with_difficulty(difficulty);
                assert_eq!(approach.right, mirrored);
                assert_eq!(approach.left, !mirrored);
                assert!(!approach.throw);
                let defender = if corner {
                    Input {
                        left: !mirrored,
                        right: mirrored,
                        ..Input::default()
                    }
                } else {
                    guard()
                };
                start_cpu_throw_against(&mut game, difficulty, defender);
                for tick in 2..=Move::Throw.startup() {
                    game.step([defender, game.cpu_input_with_difficulty(difficulty)]);
                    assert!(game.grapple.is_none(), "early capture at {tick}");
                }
                game.step([defender, game.cpu_input_with_difficulty(difficulty)]);
                assert_eq!(game.grapple.unwrap().attacker, 1);
                let mut releases = 0;
                for _ in 0..THROW_RELEASE_AGE + 2 {
                    let input = game.cpu_input_with_difficulty(difficulty);
                    assert!(!input.throw);
                    game.step([defender, input]);
                    releases += game
                        .events
                        .iter()
                        .filter(|event| matches!(event, Event::ThrowRelease { attacker: 1, .. }))
                        .count();
                }
                assert_eq!(releases, 1);
                assert_eq!(game.fighters[0].hp, MAX_HP - Move::Throw.damage());
            }
        }
    }
}

#[test]
fn crouching_away_is_observed_before_a_center_stage_throw() {
    for difficulty in [Difficulty::Normal, Difficulty::Hard] {
        for mirrored in [false, true] {
            let mut game = ready(mirrored, false, 160.0);
            game.fighters[0].guarded_ticks = 0;
            let defender = Input {
                left: !mirrored,
                right: mirrored,
                down: true,
                ..Input::default()
            };
            start_cpu_throw_against(&mut game, difficulty, defender);
            let observed = if difficulty == Difficulty::Hard {
                24
            } else {
                36
            };
            assert!(game.tick - 110 >= observed);
            assert!((game.fighters[1].x - game.fighters[0].x).abs() <= 64.0);
            while game.grapple.is_none() {
                game.step([defender, game.cpu_input_with_difficulty(difficulty)]);
            }
            assert_eq!(game.grapple.unwrap().attacker, 1);
        }
    }
}

#[test]
fn player_can_jump_or_tech_the_cpu_throw() {
    for difficulty in [Difficulty::Normal, Difficulty::Hard] {
        for mirrored in [false, true] {
            let mut jumping = ready(mirrored, false, 56.0);
            start_cpu_throw(&mut jumping, difficulty);
            jumping.step([
                Input {
                    jump: true,
                    ..Input::default()
                },
                jumping.cpu_input_with_difficulty(difficulty),
            ]);
            for _ in 0..Move::Throw.total() {
                jumping.step([
                    Input::default(),
                    jumping.cpu_input_with_difficulty(difficulty),
                ]);
                assert!(jumping.grapple.is_none());
            }
            assert_eq!(jumping.fighters[0].hp, MAX_HP);
            let mut tech = ready(mirrored, false, 56.0);
            start_cpu_throw(&mut tech, difficulty);
            while tech.grapple.is_none() {
                tech.step([guard(), tech.cpu_input_with_difficulty(difficulty)]);
            }
            for _ in 0..6 {
                tech.step([guard(), tech.cpu_input_with_difficulty(difficulty)]);
            }
            tech.step([
                Input {
                    throw: true,
                    ..guard()
                },
                tech.cpu_input_with_difficulty(difficulty),
            ]);
            assert!(tech.grapple.is_none());
            assert!(tech
                .events
                .iter()
                .any(|event| matches!(event, Event::ThrowTech { .. })));
            assert_eq!(tech.fighters[0].hp, MAX_HP);
        }
    }
}

#[test]
fn walking_out_of_the_throw_leaves_a_real_heavy_punish() {
    for difficulty in [Difficulty::Normal, Difficulty::Hard] {
        for mirrored in [false, true] {
            let mut game = ready(mirrored, false, 63.0);
            start_cpu_throw(&mut game, difficulty);
            for _ in 0..Move::Throw.startup() {
                game.step([
                    Input {
                        left: !mirrored,
                        right: mirrored,
                        ..Input::default()
                    },
                    game.cpu_input_with_difficulty(difficulty),
                ]);
                assert!(game.grapple.is_none());
            }
            game.step([
                Input {
                    heavy: true,
                    ..Input::default()
                },
                game.cpu_input_with_difficulty(difficulty),
            ]);
            for _ in 0..Move::Heavy.startup() {
                game.step([Input::default(), game.cpu_input_with_difficulty(difficulty)]);
            }
            assert_eq!(game.fighters[1].hp, MAX_HP - Move::Heavy.damage());
            assert_eq!(game.fighters[0].hp, MAX_HP);
        }
    }
}

#[test]
fn guard_observation_freezes_resets_and_restores_with_cpu_decisions() {
    let mut game = ready(false, false, 185.0);
    let observed = game.fighters[0].guarded_ticks;
    game.hitstop = 5;
    for _ in 0..5 {
        game.step([guard(), Input::default()]);
        assert_eq!(game.fighters[0].guarded_ticks, observed);
    }
    let mut restored = Snapshot::capture(&game).restore();
    for _ in 0..240 {
        let original = game.cpu_input_with_difficulty(Difficulty::Hard);
        assert_eq!(
            original,
            restored.cpu_input_with_difficulty(Difficulty::Hard)
        );
        game.step([guard(), original]);
        restored.step([guard(), original]);
        assert_eq!(Snapshot::capture(&game), Snapshot::capture(&restored));
    }
    let mut released = ready(false, false, 56.0);
    released.step([Input::default(); 2]);
    assert_eq!(released.fighters[0].guarded_ticks, 0);
    released.step([guard(), Input::default()]);
    assert_eq!(released.fighters[0].guarded_ticks, 1);
}
