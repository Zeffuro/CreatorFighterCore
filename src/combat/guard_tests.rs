use super::*;
use crate::replay::predicted_input;

fn ready() -> Match {
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    game.fighters[0].x = 280.0;
    game.fighters[1].x = 350.0;
    game
}

#[test]
fn explicit_guard_stops_forward_motion_and_blocks_at_both_walls() {
    for right_wall in [false, true] {
        let mut game = ready();
        game.fighters[1].x = if right_wall { ARENA_RIGHT } else { ARENA_LEFT };
        game.fighters[0].x = game.fighters[1].x + if right_wall { -70.0 } else { 70.0 };
        let before = game.fighters[1].x;
        let guard = Input {
            guard: true,
            left: right_wall,
            right: !right_wall,
            ..Input::default()
        };
        game.step([Input::default(), guard]);
        assert_eq!(game.fighters[1].x, before);
        assert!(game.fighters[1].guarding);
        assert_eq!(
            fighter_pose(&game.fighters[1], game.phase, true, 0).0,
            "block"
        );
        press_to_contact(
            &mut game,
            Move::Light,
            [
                Input {
                    light: true,
                    ..Input::default()
                },
                guard,
            ],
        );
        assert_eq!(game.fighters[1].hp, MAX_HP);
        assert!(game.fighters[1].blockstun);
    }
}

#[test]
fn explicit_guard_still_requires_the_correct_height_and_grounded_recovery() {
    for (crouching, level, blocked) in [
        (false, HitLevel::Mid, true),
        (true, HitLevel::Mid, true),
        (false, HitLevel::Low, false),
        (true, HitLevel::Low, true),
        (false, HitLevel::Overhead, true),
        (true, HitLevel::Overhead, false),
    ] {
        let mut game = ready();
        game.fighters[1].input.guard = true;
        game.fighters[1].crouching = crouching;
        game.resolve_hit(0, Move::Light, level, 280.0);
        assert_eq!(
            game.fighters[1].hp == MAX_HP,
            blocked,
            "{crouching}/{level:?}"
        );
    }
    for state in 0..4 {
        let mut game = ready();
        let fighter = &mut game.fighters[1];
        fighter.input.guard = true;
        match state {
            0 => fighter.y = 20.0,
            1 => fighter.stun = 5,
            2 => fighter.taunt = 10,
            _ => {
                fighter.attack = Some(Attack {
                    id: super::AttackId::from_move(Move::Heavy, HitLevel::Mid),
                    kind: Move::Heavy,
                    tick: 1,
                    connected: false,
                    confirmed_at: None,
                    level: HitLevel::Mid,
                })
            }
        }
        game.resolve_hit(0, Move::Light, HitLevel::Mid, 280.0);
        assert_eq!(game.fighters[1].hp, MAX_HP - 45);
    }
}

#[test]
fn explicit_guard_drops_offensive_edges_and_buffers_until_released() {
    let mut game = ready();
    game.hitstop = 3;
    let guard = Input {
        guard: true,
        heavy: true,
        jump: true,
        taunt: true,
        ..Input::default()
    };
    game.step([guard, Input::default()]);
    assert!(game.fighters[0].buffered_move.is_none());
    assert_eq!(game.fighters[0].buffered_jump, 0);
    for _ in 0..8 {
        game.step([
            Input {
                guard: true,
                ..Input::default()
            },
            Input::default(),
        ]);
    }
    assert!(game.fighters[0].attack.is_none());
    assert_eq!(game.fighters[0].y, 0.0);
    assert_eq!(game.fighters[0].taunt, 0);
    game.step([Input::default(); 2]);
    assert!(game.fighters[0].attack.is_none());
    game.step([
        Input {
            jump: true,
            ..Input::default()
        },
        Input::default(),
    ]);
    assert!(game.fighters[0].y > 0.0);
}

#[test]
fn explicit_guard_does_not_cancel_an_attack_or_freeze_an_airborne_actor() {
    let mut game = ready();
    game.fighters[1].x = 850.0;
    game.step([
        Input {
            heavy: true,
            ..Input::default()
        },
        Input::default(),
    ]);
    game.step([
        Input {
            guard: true,
            ..Input::default()
        },
        Input::default(),
    ]);
    assert_eq!(game.fighters[0].attack.unwrap().kind, Move::Heavy);
    assert_eq!(game.fighters[0].attack.unwrap().tick, 2);
    assert!(!game.fighters[0].guarding);
    let mut game = ready();
    game.step([
        Input {
            jump: true,
            right: true,
            ..Input::default()
        },
        Input::default(),
    ]);
    let before = (game.fighters[0].x, game.fighters[0].y);
    game.step([
        Input {
            guard: true,
            ..Input::default()
        },
        Input::default(),
    ]);
    assert!(game.fighters[0].x > before.0 && game.fighters[0].y > before.1);
    assert!(!game.fighters[0].guarding);
}

#[test]
fn guard_is_held_in_merged_and_predicted_inputs_while_attack_edges_clear() {
    let mut input = Input {
        guard: true,
        light: true,
        jump: true,
        ..Input::default()
    };
    input.clear_edges();
    assert!(input.guard && !input.light && !input.jump);
    input.merge(Input {
        guard: true,
        right: true,
        ..Input::default()
    });
    assert!(input.guard && input.right);
    assert!(predicted_input(input).guard);
    input.merge(Input::default());
    assert!(!input.guard);
}
