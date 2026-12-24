use super::*;
use crate::replay::Snapshot;

fn end_round(attacker: usize, knockout: bool, final_round: bool) -> Match {
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    game.wins[attacker] = u8::from(final_round);
    game.fighters[attacker].x = 512.0;
    game.fighters[1 - attacker].x = 572.0;
    if knockout {
        game.fighters[1 - attacker].hp = 1;
        let mut inputs = [Input::default(); 2];
        inputs[attacker].light = true;
        press_to_contact(&mut game, Move::Light, inputs);
    } else {
        game.fighters[1 - attacker].hp -= 1;
        game.time_left = 1;
        game.step([Input::default(); 2]);
    }
    game
}

#[test]
fn nonfinal_results_hold_for_three_seconds_before_the_unchanged_intro() {
    for attacker in 0..2 {
        for knockout in [false, true] {
            let mut game = end_round(attacker, knockout, false);
            assert_eq!(
                game.phase,
                Phase::RoundEnd {
                    ticks: 180,
                    winner: Some(attacker)
                }
            );
            assert_eq!(
                game.events
                    .iter()
                    .filter(|event| matches!(event, Event::RoundOver))
                    .count(),
                1
            );
            assert_eq!(
                game.events
                    .iter()
                    .filter(|event| matches!(event, Event::Knockout { .. }))
                    .count(),
                usize::from(knockout)
            );
            let time = game.time_left;
            let hp = game.fighters.each_ref().map(|fighter| fighter.hp);
            let mut replay = Snapshot::capture(&game).restore();
            let inputs = [Input {
                light: true,
                special2: true,
                jump: true,
                right: true,
                ..Input::default()
            }; 2];
            for elapsed in 1..=180 {
                game.step(inputs);
                replay.step(inputs);
                assert_eq!(Snapshot::capture(&game), Snapshot::capture(&replay));
                assert!(game.fighters.iter().all(|fighter| fighter.attack.is_none()));
                assert!(game.events.is_empty());
                assert_eq!(game.wins[attacker], 1);
                if elapsed < 180 {
                    assert_eq!(game.round, 1);
                    assert_eq!(
                        game.phase,
                        Phase::RoundEnd {
                            ticks: 180 - elapsed,
                            winner: Some(attacker)
                        }
                    );
                    assert_eq!(game.time_left, time);
                    assert_eq!(game.fighters.each_ref().map(|fighter| fighter.hp), hp);
                }
            }
            assert_eq!(game.round, 2);
            assert_eq!(game.phase, Phase::Intro(75));
            for _ in 0..75 {
                game.step(inputs);
                assert!(game.fighters.iter().all(|fighter| fighter.attack.is_none()));
            }
            assert_eq!(game.phase, Phase::Fighting);
            game.step([Input::default(); 2]);
            assert!(
                game.fighters.iter().all(|fighter| fighter.attack.is_none()),
                "result/intro inputs must never leak into the next round"
            );
            assert_eq!(
                game.fighters.each_ref().map(|fighter| fighter.hp),
                [MAX_HP; 2]
            );
        }
    }
}

#[test]
fn final_results_keep_two_seconds_and_timeout_draws_get_the_between_round_hold() {
    for attacker in 0..2 {
        for knockout in [false, true] {
            let mut game = end_round(attacker, knockout, true);
            assert_eq!(
                game.phase,
                Phase::RoundEnd {
                    ticks: 120,
                    winner: Some(attacker)
                }
            );
            for _ in 0..119 {
                game.step([Input::default(); 2]);
            }
            assert!(matches!(game.phase, Phase::RoundEnd { ticks: 1, .. }));
            game.step([Input::default(); 2]);
            assert_eq!(game.phase, Phase::MatchEnd { winner: attacker });
            assert_eq!(game.round, 1);
        }
    }
    let mut draw = Match::new();
    draw.phase = Phase::Fighting;
    draw.time_left = 1;
    draw.step([Input::default(); 2]);
    assert_eq!(
        draw.phase,
        Phase::RoundEnd {
            ticks: 180,
            winner: None
        }
    );
    assert_eq!(draw.events, [Event::RoundOver]);
    assert_eq!((draw.hitstop, draw.ko_slowdown), (0, 0));
}

#[test]
fn taunt_events_follow_accepted_actions_and_damage_can_cancel_the_same_step() {
    for player in 0..2 {
        let mut game = Match::new();
        game.phase = Phase::Fighting;
        game.fighters[0].x = 500.0;
        game.fighters[1].x = 560.0;
        let mut inputs = [Input::default(); 2];
        inputs[player].taunt = true;
        game.step(inputs);
        assert_eq!(game.events, [Event::Taunt { player }]);
        for _ in 0..10 {
            game.step(inputs);
            assert!(game.events.is_empty());
        }
        let mut contact = Match::new();
        contact.phase = Phase::Fighting;
        contact.fighters[0].x = 500.0;
        contact.fighters[1].x = 560.0;
        let mut attack = [Input::default(); 2];
        attack[1 - player].light = true;
        contact.step(attack);
        for _ in 1..Move::Light.startup() {
            contact.step([Input::default(); 2]);
        }
        contact.step(inputs);
        assert!(contact.events.contains(&Event::Taunt { player }));
        assert!(contact
            .events
            .iter()
            .any(|event| matches!(event, Event::Hit { blocked: false, .. })));
        assert_eq!(contact.fighters[player].taunt, 0);
        assert!(contact.fighters[player].stun > 0);
    }
}
