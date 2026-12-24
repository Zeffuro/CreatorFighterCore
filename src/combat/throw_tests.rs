use super::*;
use crate::replay::{replay, RecordedFrame, Snapshot};

fn ready(attacker: usize, direction: f32, x: f32, gap: f32) -> Match {
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    game.fighters[attacker].x = x;
    game.fighters[1 - attacker].x = x + direction * gap;
    game
}
fn throw_input() -> Input {
    Input {
        throw: true,
        ..Input::default()
    }
}

#[test]
fn landing_behind_a_committed_throw_is_not_a_backwards_grab() {
    for attacker in 0..2 {
        for direction in [-1.0, 1.0] {
            let mut game = ready(attacker, direction, 512.0, 60.0);
            start(&mut game, attacker);
            for _ in 1..Move::Throw.startup() {
                game.step([Input::default(); 2]);
            }
            game.fighters[1 - attacker].x = game.fighters[attacker].x - direction * 60.0;
            game.step([Input::default(); 2]);
            assert!(game.grapple.is_none());
            assert_eq!(game.fighters[1 - attacker].hp, MAX_HP);
            assert_eq!(game.fighters[attacker].facing, direction);
            assert!(game
                .events
                .iter()
                .all(|event| !matches!(event, Event::ThrowCapture { .. })));
        }
    }
}
fn start(game: &mut Match, attacker: usize) {
    let mut inputs = [Input::default(); 2];
    inputs[attacker] = throw_input();
    game.step(inputs);
}
fn until_capture(game: &mut Match, attacker: usize) {
    start(game, attacker);
    for _ in 0..Move::Throw.startup() {
        game.step([Input::default(); 2]);
    }
    assert!(game.grapple.is_some());
}

#[test]
fn throw_is_grounded_short_range_with_full_whiff_recovery() {
    for attacker in 0..2 {
        for direction in [-1.0, 1.0] {
            for gap in [64.0, 65.0] {
                let mut game = ready(attacker, direction, 500.0, gap);
                start(&mut game, attacker);
                for _ in 1..=Move::Throw.startup() {
                    assert!(game.grapple.is_none());
                    game.step([Input::default(); 2]);
                }
                assert_eq!(game.grapple.is_some(), gap == 64.0);
                if gap > 64.0 {
                    for _ in 6..33 {
                        game.step([Input::default(); 2]);
                    }
                    assert!(game.fighters[attacker].attack.is_some());
                    game.step([Input::default(); 2]);
                    assert!(game.fighters[attacker].attack.is_none());
                }
            }
            let mut airborne = ready(attacker, direction, 500.0, 50.0);
            airborne.fighters[attacker].y = 30.0;
            start(&mut airborne, attacker);
            assert!(airborne.fighters[attacker].attack.is_none());
        }
    }
}

#[test]
fn throw_ignores_guard_but_jump_and_stun_protection_escape() {
    for attacker in 0..2 {
        let victim = 1 - attacker;
        let mut game = ready(attacker, 1.0, 400.0, 50.0);
        start(&mut game, attacker);
        for _ in 0..5 {
            let mut inputs = [Input::default(); 2];
            inputs[victim].guard = true;
            game.step(inputs);
        }
        assert!(game.grapple.is_some());
        let mut jump = ready(attacker, 1.0, 400.0, 50.0);
        start(&mut jump, attacker);
        for _ in 0..4 {
            jump.step([Input::default(); 2]);
        }
        let mut inputs = [Input::default(); 2];
        inputs[victim].jump = true;
        jump.step(inputs);
        assert!(jump.grapple.is_none());
        for blockstun in [false, true] {
            let mut protected = ready(attacker, 1.0, 400.0, 50.0);
            protected.fighters[victim].stun = 5;
            protected.fighters[victim].blockstun = blockstun;
            start(&mut protected, attacker);
            for _ in 0..9 {
                protected.step([Input::default(); 2]);
            }
            assert!(protected.grapple.is_none());
            assert_eq!(protected.fighters[victim].hp, MAX_HP);
        }
    }
}

#[test]
fn tech_first_last_and_late_checks_are_exact_and_guard_compatible() {
    for attacker in 0..2 {
        for direction in [-1.0, 1.0] {
            for age in [0, 7, 8] {
                let mut game = ready(attacker, direction, 500.0, 50.0);
                start(&mut game, attacker);
                let mut tech_count = 0;
                let mut release_count = 0;
                for tick in 1..60 {
                    let mut inputs = [Input::default(); 2];
                    if tick == usize::from(Move::Throw.startup()) + age {
                        inputs[1 - attacker] = Input {
                            guard: true,
                            ..throw_input()
                        };
                    }
                    game.step(inputs);
                    tech_count += game
                        .events
                        .iter()
                        .filter(|e| matches!(e, Event::ThrowTech { .. }))
                        .count();
                    release_count += game
                        .events
                        .iter()
                        .filter(|e| matches!(e, Event::ThrowRelease { .. }))
                        .count();
                }
                assert_eq!(tech_count, usize::from(age < 8));
                assert_eq!(release_count, usize::from(age >= 8));
                assert_eq!(
                    game.fighters[1 - attacker].hp,
                    MAX_HP - if age < 8 { 0 } else { 120 }
                );
                assert!(game.grapple.is_none());
                assert!(game
                    .fighters
                    .iter()
                    .all(|f| f.throw_pose.is_none() && f.attack.is_none()));
            }
        }
    }
}

#[test]
fn simultaneous_throws_are_symmetric_without_stale_input_techs() {
    for direction in [-1.0, 1.0] {
        let mut game = ready(0, direction, 500.0, 50.0);
        game.step([throw_input(); 2]);
        for _ in 0..5 {
            game.step([Input::default(); 2]);
        }
        assert_eq!(
            game.events
                .iter()
                .filter(|e| matches!(e, Event::ThrowTech { .. }))
                .count(),
            1
        );
        assert_eq!(game.fighters[0].stun, game.fighters[1].stun);
        assert_eq!(game.fighters[0].hp, MAX_HP);
        assert!(game.grapple.is_none());
        let mut stale = ready(0, direction, 500.0, 50.0);
        stale.fighters[1].input = throw_input();
        stale.fighters[1].buffered_move = Some((AttackId::Throw, 1));
        stale.fighters[1].taunt = 20;
        until_capture(&mut stale, 0);
        assert!(stale.grapple.is_some());
    }
}

#[test]
fn wall_binding_is_stable_and_release_damage_and_events_happen_once() {
    for attacker in 0..2 {
        for direction in [-1.0, 1.0] {
            let x = if direction > 0.0 {
                ARENA_RIGHT - 48.0
            } else {
                ARENA_LEFT + 48.0
            };
            let mut game = ready(attacker, direction, x, 48.0);
            until_capture(&mut game, attacker);
            let mut releases = 0;
            for _ in 0..100 {
                game.step([Input::default(); 2]);
                if let Some(grapple) = game.grapple {
                    if grapple.age < THROW_TECH_CHECKS {
                        let gap = (game.fighters[0].x - game.fighters[1].x).abs();
                        assert!(gap > 0.0 && gap <= THROW_RANGE);
                        assert_eq!(game.fighters[1 - attacker].y, 0.0);
                    }
                    for f in &game.fighters {
                        assert!((ARENA_LEFT..=ARENA_RIGHT).contains(&f.x));
                    }
                }
                releases += game
                    .events
                    .iter()
                    .filter(|e| matches!(e, Event::ThrowRelease { .. }))
                    .count();
            }
            assert_eq!(releases, 1);
            assert_eq!(game.fighters[1 - attacker].hp, MAX_HP - 120);
        }
    }
}

#[test]
fn projectile_interrupts_hold_including_release_frame_and_victim_is_protected() {
    for attacker in 0..2 {
        for direction in [-1.0, 1.0] {
            for release_frame in [false, true] {
                let mut game = ready(attacker, direction, 400.0, 50.0);
                until_capture(&mut game, attacker);
                if release_frame {
                    for _ in 0..THROW_RELEASE_AGE - 1 {
                        game.step([Input::default(); 2]);
                    }
                }
                let x = game.fighters[attacker].x;
                game.projectiles.push(Projectile {
                    owner: 1 - attacker,
                    x: x + direction * 5.4,
                    y: 114.0,
                    direction: -direction,
                    life: 20,
                });
                game.step([Input::default(); 2]);
                assert!(game.grapple.is_none());
                assert_eq!(game.fighters[1 - attacker].hp, MAX_HP);
                assert!(game.fighters[attacker].hp < MAX_HP);
                assert!(!game
                    .events
                    .iter()
                    .any(|e| matches!(e, Event::ThrowRelease { .. })));
                assert!(game.fighters.iter().all(|f| f.throw_pose.is_none()));
            }
        }
    }
}

#[test]
fn timeout_and_ko_clear_hold_and_snapshots_restore_every_hold_tick() {
    let mut game = ready(0, 1.0, 400.0, 50.0);
    until_capture(&mut game, 0);
    let snapshot = Snapshot::capture(&game);
    let frames: Vec<_> = (game.tick..game.tick + 80)
        .map(|tick| RecordedFrame {
            tick,
            inputs: [Input::default(); 2],
        })
        .collect();
    let reference = replay(&snapshot, &frames).unwrap();
    for age in 0..=usize::from(THROW_RELEASE_AGE) {
        let split = replay(&snapshot, &frames[..age]).unwrap();
        let restored = replay(&Snapshot::capture(&split), &frames[age..]).unwrap();
        assert_eq!(Snapshot::capture(&reference), Snapshot::capture(&restored));
    }
    game.time_left = 1;
    game.step([Input::default(); 2]);
    assert!(matches!(game.phase, Phase::RoundEnd { .. }));
    assert!(game.grapple.is_none());
    assert!(game.fighters.iter().all(|f| f.throw_pose.is_none()));
    let mut ko = snapshot.restore();
    ko.fighters[1].hp = 120;
    for _ in 0..THROW_RELEASE_AGE {
        ko.step([Input::default(); 2]);
    }
    assert_eq!(ko.fighters[1].hp, 0);
    assert!(matches!(ko.phase, Phase::RoundEnd { .. }));
    assert!(ko.grapple.is_none());
}

#[test]
fn chord_only_combines_a_single_fresh_sample() {
    let chord = Input {
        light: true,
        kick: true,
        ..Input::default()
    }
    .with_throw_chord();
    assert!(chord.throw && !chord.light && !chord.kick);
    let mut queue = Input {
        light: true,
        ..Input::default()
    }
    .with_throw_chord();
    queue.merge(
        Input {
            kick: true,
            ..Input::default()
        }
        .with_throw_chord(),
    );
    assert!(!queue.throw && queue.light && queue.kick);
}

#[test]
fn stun_and_wakeup_protection_cover_five_capture_checks_after_transition() {
    for wakeup in [false, true] {
        let mut game = ready(0, 1.0, 400.0, 50.0);
        game.fighters[1].stun = 1;
        if wakeup {
            game.fighters[1].knockdown = 1;
        }
        game.step([Input::default(); 2]);
        assert_eq!(game.fighters[1].throw_protection, 5);
        for remaining in [4, 3, 2, 1, 0] {
            game.fighters[0].attack = Some(Attack {
                id: super::AttackId::from_move(Move::Throw, HitLevel::Mid),
                kind: Move::Throw,
                tick: 5,
                connected: false,
                confirmed_at: None,
                level: HitLevel::Mid,
            });
            game.step([Input::default(); 2]);
            assert_eq!(game.fighters[1].throw_protection, remaining);
            assert_eq!(game.grapple.is_some(), remaining == 0);
        }
    }
}

#[test]
fn startup_strike_interrupts_throw_and_throw_cannot_cancel_or_be_canceled() {
    let mut game = ready(0, 1.0, 400.0, 50.0);
    start(&mut game, 0);
    game.fighters[1].attack = Some(Attack {
        id: super::AttackId::from_move(Move::Light, HitLevel::Mid),
        kind: Move::Light,
        tick: 5,
        connected: false,
        confirmed_at: None,
        level: HitLevel::Mid,
    });
    game.step([Input::default(); 2]);
    assert!(game.fighters[0].stun > 0);
    assert!(game.fighters[0].attack.is_none());
    for _ in 0..10 {
        game.step([Input::default(); 2]);
    }
    assert!(game.grapple.is_none());
    for kind in [
        Move::Light,
        Move::Heavy,
        Move::Kick,
        Move::Solar,
        Move::SolarClub,
    ] {
        assert!(!kind.can_cancel_into(Move::Throw));
        assert!(!Move::Throw.can_cancel_into(kind));
    }
}

#[test]
fn throw_uses_existing_six_tick_buffer_and_preserves_hitstop_edges() {
    let mut game = ready(0, 1.0, 400.0, 50.0);
    game.fighters[0].stun = 4;
    start(&mut game, 0);
    for _ in 0..3 {
        game.step([Input::default(); 2]);
    }
    assert!(game.fighters[0].attack.is_none());
    game.step([Input::default(); 2]);
    assert_eq!(game.fighters[0].attack.unwrap().kind, Move::Throw);
    let mut frozen = ready(0, 1.0, 400.0, 50.0);
    frozen.hitstop = 8;
    start(&mut frozen, 0);
    for _ in 0..7 {
        frozen.step([Input::default(); 2]);
    }
    assert!(frozen.fighters[0].attack.is_none());
    assert_eq!(frozen.fighters[0].buffered_move, Some((AttackId::Throw, 6)));
    frozen.step([Input::default(); 2]);
    assert_eq!(frozen.fighters[0].attack.unwrap().kind, Move::Throw);
}

#[test]
fn captured_victim_cannot_be_hit_by_attackers_projectile() {
    for attacker in 0..2 {
        let mut game = ready(attacker, 1.0, 400.0, 50.0);
        until_capture(&mut game, attacker);
        let target_x = game.fighters[1 - attacker].x;
        game.projectiles.push(Projectile {
            owner: attacker,
            x: target_x - 5.4,
            y: 114.0,
            direction: 1.0,
            life: 20,
        });
        game.step([Input::default(); 2]);
        assert_eq!(game.fighters[1 - attacker].hp, MAX_HP);
        assert!(game.grapple.is_some());
        assert!(!game.events.iter().any(|e| matches!(e, Event::Hit { .. })));
    }
}
