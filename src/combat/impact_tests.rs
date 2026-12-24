use super::*;
use crate::replay::{predicted_input, replay, RecordedFrame, Snapshot};

const TIERS: [(Move, u16, u16); 5] = [
    (Move::Light, 4, 2),
    (Move::Kick, 6, 2),
    (Move::Heavy, 11, 3),
    (Move::Solar, 9, 3),
    (Move::SolarClub, 14, 3),
];

fn ready() -> Match {
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    game.fighters[0].x = 280.0;
    game.fighters[1].x = 350.0;
    game
}

fn input(kind: Move) -> Input {
    match kind {
        Move::Light => Input {
            light: true,
            ..Input::default()
        },
        Move::Kick => Input {
            kick: true,
            ..Input::default()
        },
        Move::Heavy => Input {
            heavy: true,
            ..Input::default()
        },
        Move::Solar => Input {
            special: true,
            ..Input::default()
        },
        Move::Throw => Input {
            throw: true,
            ..Input::default()
        },
        Move::SolarClub => Input {
            special2: true,
            ..Input::default()
        },
    }
}

#[test]
fn actual_contacts_emit_the_move_and_use_shorter_guard_pauses() {
    for (kind, hit, guard) in TIERS {
        for blocked in [false, true] {
            let mut game = ready();
            press_to_contact(
                &mut game,
                kind,
                [
                    input(kind),
                    Input {
                        right: blocked,
                        ..Input::default()
                    },
                ],
            );
            assert_eq!(game.hitstop, if blocked { guard } else { hit }, "{kind:?}");
            assert!(game.events.iter().any(|event| matches!(event,
                Event::Hit { kind: actual_kind, blocked: actual_guard, .. }
                if *actual_kind == kind && *actual_guard == blocked)));
            assert!(guard < hit);
        }
    }
}

#[test]
fn every_impact_tier_freezes_motion_and_buffers_attack_and_jump() {
    for (kind, hit, guard) in TIERS {
        for blocked in [false, true] {
            let mut game = ready();
            game.fighters[1].input.right = blocked;
            game.resolve_hit(0, kind, HitLevel::Mid, 280.0);
            let duration = if blocked { guard } else { hit };
            let before = game.fighters.clone();
            let time_left = game.time_left;
            for tick in 0..duration {
                game.step([
                    Input {
                        jump: tick == 0,
                        light: tick == 0,
                        right: true,
                        ..Input::default()
                    },
                    Input {
                        right: blocked,
                        ..Input::default()
                    },
                ]);
                assert_eq!(game.hitstop, duration - tick - 1);
                assert_eq!(game.time_left, time_left);
                for (f, old) in game.fighters.iter().zip(&before) {
                    assert_eq!(
                        (f.x, f.y, f.animation_tick, f.stun),
                        (old.x, old.y, old.animation_tick, old.stun)
                    );
                }
                assert_eq!(game.fighters[0].buffered_jump, 6);
                assert_eq!(
                    game.fighters[0].buffered_move,
                    Some((AttackId::ForwardPunch, 6))
                );
            }
            game.step([
                Input {
                    right: true,
                    ..Input::default()
                },
                Input::default(),
            ]);
            assert!(game.fighters[0].y > 0.0, "{kind:?}/{blocked}");
            assert_eq!(game.fighters[0].attack.unwrap().kind, Move::Light);
            assert_eq!(game.fighters[0].buffered_jump, 0);
            assert!(game.fighters[0].buffered_move.is_none());
            assert_eq!(game.time_left, time_left - 1);
        }
    }
}

#[test]
fn whiffs_and_projectile_flight_do_not_pause_the_match() {
    for (kind, _, _) in TIERS {
        let mut game = ready();
        game.fighters[1].x = 850.0;
        let time_left = game.time_left;
        game.step([input(kind), Input::default()]);
        for _ in 0..3 {
            assert_eq!(game.hitstop, 0, "{kind:?}");
            assert!(!game
                .events
                .iter()
                .any(|event| matches!(event, Event::Hit { .. })));
            game.step([Input::default(); 2]);
        }
        assert_eq!(game.time_left, time_left - 4);
    }
}

#[test]
fn simultaneous_trades_keep_the_larger_pause_in_either_resolution_order() {
    for [left, right] in [[Move::Light, Move::Heavy], [Move::Heavy, Move::Light]] {
        let mut game = ready();
        game.fighters[1].x = game.fighters[0].x + 90.0;
        let startup = left.startup().max(right.startup());
        for tick in 1..=startup + 1 {
            game.step([
                if tick == startup - left.startup() + 1 {
                    input(left)
                } else {
                    Input::default()
                },
                if tick == startup - right.startup() + 1 {
                    input(right)
                } else {
                    Input::default()
                },
            ]);
        }
        assert_eq!(game.fighters[0].hp, MAX_HP - right.damage());
        assert_eq!(game.fighters[1].hp, MAX_HP - left.damage());
        assert_eq!(
            game.events
                .iter()
                .filter(|e| matches!(e, Event::Hit { .. }))
                .count(),
            2
        );
        assert_eq!(game.hitstop, 11);
    }
    let mut game = ready();
    game.resolve_hit(0, Move::Heavy, HitLevel::Mid, 280.0);
    game.fighters[0].input.left = true;
    game.resolve_hit(1, Move::Light, HitLevel::Mid, 350.0);
    assert!(game.fighters[0].blockstun);
    assert_eq!(game.hitstop, 11);
}

#[test]
fn every_tier_restores_buffered_inputs_and_resimulates_without_duplicate_events() {
    for (kind, _, _) in TIERS {
        let mut game = ready();
        press_to_contact(&mut game, kind, [input(kind), Input::default()]);
        let pressed = Input {
            right: true,
            kick: true,
            jump: true,
            ..Input::default()
        };
        game.step([pressed, Input::default()]);
        let checkpoint = Snapshot::capture(&game);
        let frames: Vec<_> = (0..90)
            .map(|offset| RecordedFrame {
                tick: checkpoint.tick() + offset,
                inputs: [predicted_input(pressed), Input::default()],
            })
            .collect();
        for frame in &frames {
            game.step(frame.inputs);
        }
        let resimulated = replay(&checkpoint, &frames).unwrap();
        assert_eq!(
            Snapshot::capture(&game),
            Snapshot::capture(&resimulated),
            "{kind:?}"
        );
        assert!(resimulated.events.is_empty());
    }
}
