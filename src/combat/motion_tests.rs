use super::*;
use crate::replay::Snapshot;

fn ready(owner: usize, direction: f32, blocked: Option<bool>) -> (Match, [Input; 2]) {
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    game.fighters[owner].x = 512.0;
    game.fighters[1 - owner].x = 512.0 + direction * if blocked.is_some() { 70.0 } else { 300.0 };
    let mut input = [Input::default(); 2];
    input[owner].heavy = true;
    input[1 - owner].guard = blocked == Some(true);
    game.step(input);
    input[owner].clear_edges();
    (game, input)
}

fn until_follow(game: &mut Match, owner: usize, input: [Input; 2]) {
    while game.fighters[owner].attack.unwrap().tick < 18 || game.hitstop > 0 {
        game.step(input);
    }
}

#[test]
fn heavy_whiff_carries_forward_block_recoils_and_hit_keeps_its_confirm_spacing() {
    for owner in [0, 1] {
        for direction in [-1.0, 1.0] {
            for outcome in [None, Some(true), Some(false)] {
                let (mut game, input) = ready(owner, direction, outcome);
                until_follow(&mut game, owner, input);
                assert_eq!(game.fighters[owner].x, 512.0);
                let hp = game.fighters[1 - owner].hp;
                for frame in 1..=4 {
                    game.step(input);
                    let step = match outcome {
                        None => 2.0,
                        Some(true) => -2.0,
                        Some(false) => 0.0,
                    };
                    assert_eq!(
                        game.fighters[owner].x,
                        512.0 + direction * step * frame as f32
                    );
                    assert_eq!(game.fighters[1 - owner].hp, hp);
                    assert!(game.fighters[owner].hitbox().is_none());
                }
                let x = game.fighters[owner].x;
                while game.fighters[owner].attack.is_some() {
                    game.step(input);
                    assert_eq!(game.fighters[owner].x, x);
                    assert_eq!(game.fighters[1 - owner].hp, hp);
                }
            }
        }
    }
}

#[test]
fn follow_through_motion_freezes_with_input_buffer_and_restores_at_each_step() {
    for blocked in [None, Some(true)] {
        let (mut game, input) = ready(0, 1.0, blocked);
        until_follow(&mut game, 0, input);
        game.step(input);
        game.hitstop = 3;
        let x = game.fighters[0].x;
        let mut buffered = input;
        buffered[0].jump = true;
        game.step(buffered);
        for _ in 0..2 {
            game.step(input);
            assert_eq!(game.fighters[0].x, x);
            assert_eq!(game.fighters[0].buffered_jump, 6);
        }
        for _ in 0..5 {
            let mut restored = Snapshot::capture(&game).restore();
            game.step(input);
            restored.step(input);
            assert_eq!(Snapshot::capture(&game), Snapshot::capture(&restored));
        }
    }
}

#[test]
fn grounded_follow_through_clamps_at_both_walls_and_airborne_whiffs_do_not_surge() {
    for owner in [0, 1] {
        for direction in [-1.0, 1.0] {
            for blocked in [false, true] {
                let (mut game, input) = ready(owner, direction, blocked.then_some(true));
                let wall = if direction > 0.0 {
                    ARENA_RIGHT
                } else {
                    ARENA_LEFT
                };
                if blocked {
                    game.fighters[owner].x = if direction > 0.0 {
                        ARENA_LEFT
                    } else {
                        ARENA_RIGHT
                    };
                    game.fighters[1 - owner].x = game.fighters[owner].x + direction * 70.0;
                } else {
                    game.fighters[owner].x = wall;
                    game.fighters[1 - owner].x = wall;
                    game.fighters[1 - owner].y = 300.0;
                }
                let before = game.fighters[owner].x;
                until_follow(&mut game, owner, input);
                for _ in 0..4 {
                    game.step(input);
                }
                assert_eq!(game.fighters[owner].x, before);
                assert_eq!(game.fighters[1 - owner].hp, MAX_HP);
            }
            let (mut game, input) = ready(owner, direction, None);
            for fighter in &mut game.fighters {
                fighter.y = 300.0;
            }
            until_follow(&mut game, owner, input);
            let x = game.fighters[owner].x;
            for _ in 0..4 {
                game.step(input);
            }
            assert_eq!(game.fighters[owner].x, x);
            assert!(game.fighters[owner].y > 0.0);
        }
    }
}
