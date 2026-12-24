use super::*;
use crate::training::DummyBehavior;
use creator_fighter::{CharacterId, Event, MatchRules, MoveFamily, Phase};

fn setup(character: CharacterId, route: usize) -> (Training, Match) {
    let training = Training {
        selected_route: route,
        ..Training::default()
    };
    let mut game = Match::with_fighters(MatchRules::default(), [character; 2]);
    game.phase = Phase::Fighting;
    game.fighters[0].x = 400.0;
    game.fighters[1].x = 470.0;
    (training, game)
}

fn command(id: AttackId) -> Input {
    Input {
        light: id.family() == MoveFamily::Punch,
        kick: id.family() == MoveFamily::Kick,
        heavy: id.family() == MoveFamily::Heavy,
        special: id == AttackId::Solar,
        special2: id == AttackId::SolarClub,
        down: id.spec().stance == AttackStance::Low,
        right: matches!(id, AttackId::ForwardPunch | AttackId::ForwardKick),
        ..Input::default()
    }
}

fn advance(training: &mut Training, game: &mut Match, input: Input) {
    assert!(!training.hold_rehearsal(game, input));
    training.before_step(game);
    let before = game.clone();
    game.step([input, training.dummy_input(game)]);
    training
        .coach
        .observe(&before, game, input, training.selected_route);
    training.observe_rehearsal();
    training.after_step(game);
}

#[test]
fn every_route_can_pause_without_changing_simulation_or_hiding_guard_gaps() {
    for character in [CharacterId::Striker, CharacterId::Powerhouse] {
        for (index, route) in ROUTES.iter().enumerate() {
            let (mut training, mut game) = setup(character, index);
            let ids = route.attack_ids();
            let mut sent = false;
            let mut waits = 0;
            for _ in 0..260 {
                if training.result_action().is_some() {
                    break;
                }
                let input = if !sent {
                    sent = true;
                    command(ids[0])
                } else if training.rehearsal.waiting {
                    let frozen = game.clone();
                    let coach = format!("{:?}", training.coach);
                    for _ in 0..600 {
                        assert!(training.hold_rehearsal(&game, Input::default()));
                    }
                    assert_eq!(game, frozen);
                    assert_eq!(format!("{:?}", training.coach), coach);
                    waits += 1;
                    command(ids[training.coach.matched])
                } else {
                    Input::default()
                };
                advance(&mut training, &mut game, input);
            }
            assert!(training.result_action().is_some(), "{character:?}/{index}");
            assert!(waits > 0, "{character:?}/{index}");
            if route.is_reset() {
                assert_eq!(training.coach.status, CoachStatus::Reset);
                let mut blocked = game
                    .events
                    .iter()
                    .any(|event| matches!(event, Event::Hit { blocked: true, .. }));
                for _ in 0..80 {
                    advance(&mut training, &mut game, Input::default());
                    blocked |= game
                        .events
                        .iter()
                        .any(|event| matches!(event, Event::Hit { blocked: true, .. }));
                }
                assert!(
                    blocked,
                    "{character:?}/{index}: a real reset remains guardable"
                );
            } else {
                assert_eq!(
                    training.coach.status,
                    CoachStatus::CompletedTrue,
                    "{character:?}/{index}: {:?}",
                    training.coach
                );
                assert_eq!(training.coach.matched, ids.len());
            }
            assert_eq!(training.result_action(), Some(true));
        }
    }
}

#[test]
fn wrong_button_is_a_safe_retryable_prompt_while_waiting() {
    let (mut training, mut game) = setup(CharacterId::Powerhouse, 5);
    advance(&mut training, &mut game, command(AttackId::StandPunch));
    for _ in 0..30 {
        if training.rehearsal.waiting {
            break;
        }
        advance(&mut training, &mut game, Input::default());
    }
    let frozen = game.clone();
    assert!(training.hold_rehearsal(&game, command(AttackId::Heavy)));
    assert!(training.rehearsal.wrong_button);
    assert_eq!(training.coach.status, CoachStatus::InProgress);
    assert_eq!(training.coach.matched, 1);
    assert_eq!(game, frozen);
    assert!(!training.hold_rehearsal(&game, command(AttackId::StandKick)));
    assert!(!training.rehearsal.wrong_button);
}

#[test]
fn real_time_keeps_real_recovery_and_retry_restores_the_dummy() {
    for character in [CharacterId::Striker, CharacterId::Powerhouse] {
        let (mut training, mut game) = setup(character, 5);
        training.pace = PracticePace::RealTime;
        advance(&mut training, &mut game, command(AttackId::StandPunch));
        for _ in 0..100 {
            advance(&mut training, &mut game, Input::default());
        }
        assert_eq!(training.coach.status, CoachStatus::Failed);
        assert_eq!(training.result_action(), Some(false));
        assert!(training.dummy_input(&game).guard);
        training.reset();
        assert_eq!(training.pace, PracticePace::RealTime);
        assert_eq!(training.settings.behavior, DummyBehavior::AfterFirstHit);
        assert!(!training.dummy_input(&game).guard);
        assert!(!training.rehearsal.waiting);
        assert_eq!(training.result_action(), None);
    }
}

#[test]
fn mirrored_direction_and_low_prompts_require_the_correct_stance() {
    assert!(matches_button(
        Input {
            light: true,
            left: true,
            ..Input::default()
        },
        AttackId::ForwardPunch,
        -1.0
    ));
    assert!(!matches_button(
        Input {
            light: true,
            right: true,
            ..Input::default()
        },
        AttackId::ForwardPunch,
        -1.0
    ));
    assert!(matches_button(
        Input {
            kick: true,
            down: true,
            ..Input::default()
        },
        AttackId::LowKick,
        1.0
    ));
    assert!(!matches_button(
        Input {
            kick: true,
            ..Input::default()
        },
        AttackId::LowKick,
        1.0
    ));
    assert!(!matches_button(
        Input {
            heavy: true,
            guard: true,
            ..Input::default()
        },
        AttackId::Heavy,
        1.0
    ));
}
