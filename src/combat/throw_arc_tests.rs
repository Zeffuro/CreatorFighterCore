use super::*;
use crate::replay::{replay, RecordedFrame, Snapshot};

fn capture(attacker: usize, direction: f32, x: f32) -> Match {
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    game.fighters[attacker].x = x;
    game.fighters[1 - attacker].x = x + 48.0 * direction;
    let mut input = [Input::default(); 2];
    input[attacker].throw = true;
    game.step(input);
    for _ in 0..Move::Throw.startup() {
        game.step([Input::default(); 2]);
    }
    assert!(game.grapple.is_some());
    game
}

#[test]
fn overhead_arc_swaps_sides_with_grounded_impact_for_both_roles_and_walls() {
    for attacker in 0..2 {
        for direction in [-1.0, 1.0] {
            let back_wall = if direction > 0.0 {
                ARENA_LEFT
            } else {
                ARENA_RIGHT
            };
            for x in [ARENA_LEFT + 48.0, 512.0, ARENA_RIGHT - 48.0, back_wall] {
                let mut game = capture(attacker, direction, x);
                let victim = 1 - attacker;
                let mut high_point = 0.0_f32;
                let mut crossed_above = false;
                for age in 1..=THROW_RELEASE_AGE {
                    game.step([Input::default(); 2]);
                    assert!(game
                        .fighters
                        .iter()
                        .all(|f| (ARENA_LEFT..=ARENA_RIGHT).contains(&f.x) && f.y >= 0.0));
                    high_point = high_point.max(game.fighters[victim].y);
                    let relative =
                        (game.fighters[victim].x - game.fighters[attacker].x) * direction;
                    crossed_above |= relative < 0.0 && game.fighters[victim].y >= 88.0;
                    assert_eq!(
                        game.fighters[victim].hp,
                        MAX_HP
                            - if age == THROW_RELEASE_AGE {
                                Move::Throw.damage()
                            } else {
                                0
                            }
                    );
                    if age < THROW_TECH_CHECKS {
                        assert_eq!(game.fighters[victim].y, 0.0);
                        assert!(relative > 0.0 && relative <= THROW_RANGE);
                    }
                    if (THROW_TECH_CHECKS..THROW_TOSS_AGE).contains(&age) {
                        let [grip, collar] = game.grapple_contact_points().unwrap();
                        assert!((grip[0] - collar[0]).abs() < 0.001);
                        assert!((grip[1] - collar[1]).abs() < 0.001);
                    }
                }
                assert!(high_point >= 100.0 && crossed_above);
                assert!(game.grapple.is_none());
                assert!(
                    (game.fighters[victim].x - game.fighters[attacker].x) * direction <= -128.0
                );
                assert_eq!(game.fighters[victim].y, 0.0);
                assert_eq!(game.fighters[attacker].facing, -direction);
                assert_eq!(game.fighters[victim].facing, -direction);
                assert!(game
                    .events
                    .iter()
                    .any(|e| matches!(e, Event::ThrowRelease { y, direction: d, .. }
                    if *y == 16.0 && *d == -direction)));
                assert_eq!(game.hitstop, 7);
            }
        }
    }
}

#[test]
fn restoring_each_overhead_tick_reproduces_the_same_landing_and_events() {
    for attacker in 0..2 {
        for direction in [-1.0, 1.0] {
            let game = capture(attacker, direction, 512.0);
            let start = Snapshot::capture(&game);
            let frames: Vec<_> = (game.tick..game.tick + 110)
                .map(|tick| RecordedFrame {
                    tick,
                    inputs: [Input::default(); 2],
                })
                .collect();
            let expected = replay(&start, &frames).unwrap();
            for split in 0..=usize::from(THROW_RELEASE_AGE + 7) {
                let before = replay(&start, &frames[..split]).unwrap();
                let restored = replay(&Snapshot::capture(&before), &frames[split..]).unwrap();
                assert_eq!(Snapshot::capture(&restored), Snapshot::capture(&expected));
            }
        }
    }
}

#[test]
fn interruption_or_timeout_at_each_arc_age_clears_binding_and_bodies_settle() {
    for attacker in 0..2 {
        for direction in [-1.0, 1.0] {
            for age in 0..THROW_RELEASE_AGE {
                for timeout in [false, true] {
                    let mut game = capture(attacker, direction, 512.0);
                    for _ in 0..age {
                        game.step([Input::default(); 2]);
                    }
                    if timeout {
                        game.time_left = 1;
                    } else {
                        let body = game.fighters[attacker].hurtboxes()[1];
                        game.projectiles.push(Projectile {
                            owner: 1 - attacker,
                            x: body.x + body.w * 0.5 + direction * 5.4,
                            y: body.y + body.h * 0.5,
                            direction: -direction,
                            life: 1,
                        });
                    }
                    game.step([Input::default(); 2]);
                    assert!(
                        game.grapple.is_none(),
                        "{attacker}/{direction}/{age}/{timeout}"
                    );
                    assert_eq!(game.fighters[1 - attacker].hp, MAX_HP);
                    assert!(game.fighters.iter().all(|f| f.throw_pose.is_none()));
                    assert!(!game
                        .events
                        .iter()
                        .any(|e| matches!(e, Event::ThrowRelease { .. })));
                    for _ in 0..80 {
                        game.step([Input::default(); 2]);
                    }
                    assert!(game.fighters.iter().all(|f| f.y == 0.0));
                }
            }
        }
    }
}
