use creator_fighter::{CharacterId, Event, Input, Match, MatchRules, Phase};

fn ready(character: CharacterId, player: usize, stun: u16) -> Match {
    let mut game = Match::with_fighters(MatchRules::default(), [character; 2]);
    game.phase = Phase::Fighting;
    game.fighters[0].x = 200.0;
    game.fighters[1].x = 800.0;
    game.fighters[player].stun = stun;
    game
}

fn inputs(player: usize, input: Input) -> [Input; 2] {
    let mut inputs = [Input::default(); 2];
    inputs[player] = input;
    inputs
}

#[test]
fn attack_and_jump_buffers_accept_five_blocked_updates_and_expire_at_six() {
    for character in [CharacterId::Striker, CharacterId::Powerhouse] {
        for player in 0..2 {
            for blocked_updates in [4, 5, 6, 7] {
                for jump in [false, true] {
                    let mut game = ready(character, player, blocked_updates);
                    let edge = Input {
                        light: !jump,
                        jump,
                        ..Input::default()
                    };
                    let mut attack_started = false;
                    game.step(inputs(player, edge));
                    for _ in 0..8 {
                        attack_started |= game.events.iter().any(|event|
                            matches!(event, Event::AttackStarted { player: owner, .. } if *owner == player));
                        game.step([Input::default(); 2]);
                    }
                    let started = if jump {
                        game.fighters[player].y > 0.0
                    } else {
                        attack_started
                    };
                    assert_eq!(
                        started,
                        blocked_updates < 6,
                        "{character:?} player {player} stun {blocked_updates} jump {jump}"
                    );
                }
            }
        }
    }
}

#[test]
fn hitstop_preserves_the_full_buffer_window_and_replays_deterministically() {
    for character in [CharacterId::Striker, CharacterId::Powerhouse] {
        for player in 0..2 {
            for hitstop in [1, 10, 60] {
                for jump in [false, true] {
                    let mut game = ready(character, player, 5);
                    game.hitstop = hitstop;
                    game.step(inputs(
                        player,
                        Input {
                            light: !jump,
                            jump,
                            ..Input::default()
                        },
                    ));
                    let mut replayed = game.clone();
                    for _ in 1..hitstop {
                        game.step([Input::default(); 2]);
                        replayed.step([Input::default(); 2]);
                        assert_eq!(game.fighters[player].stun, 5);
                        assert!(game.fighters[player].attack.is_none());
                        assert_eq!(game.fighters[player].y, 0.0);
                    }
                    for _ in 0..5 {
                        game.step([Input::default(); 2]);
                        replayed.step([Input::default(); 2]);
                        assert!(game.fighters[player].attack.is_none());
                        assert_eq!(game.fighters[player].y, 0.0);
                    }
                    game.step([Input::default(); 2]);
                    replayed.step([Input::default(); 2]);
                    assert_eq!(game, replayed);
                    assert_eq!(game.fighters[player].y > 0.0, jump);
                    assert_eq!(game.fighters[player].attack.is_some(), !jump);
                }
            }
        }
    }
}

#[test]
fn render_frame_tap_staging_survives_release_and_consumes_each_edge_once() {
    for character in [CharacterId::Striker, CharacterId::Powerhouse] {
        for player in 0..2 {
            let mut queued = Input::default();
            queued.merge(Input {
                light: true,
                right: true,
                ..Input::default()
            });
            queued.merge(Input::default());
            assert!(queued.light && !queued.right);
            let mut game = ready(character, player, 0);
            game.step(inputs(player, queued));
            assert!(game.fighters[player].attack.is_some());
            queued.clear_edges();
            let mut starts = 1;
            for _ in 0..90 {
                queued.merge(Input::default());
                game.step(inputs(player, queued));
                starts += game.events.iter().filter(|event|
                    matches!(event, Event::AttackStarted { player: owner, .. } if *owner == player)).count();
                queued.clear_edges();
            }
            assert_eq!(starts, 1);
        }
    }
}
