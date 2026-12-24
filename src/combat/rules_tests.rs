use super::*;
use crate::replay::Snapshot;

fn rules(seconds: u16, wins: u8) -> MatchRules {
    MatchRules {
        round_seconds: seconds,
        wins_required: wins,
    }
}

fn step(game: &mut Match, ticks: u32) {
    for _ in 0..ticks {
        game.step([Input::default(); 2]);
    }
}

#[test]
fn rules_validate_normalize_and_serialize_strictly() {
    assert_eq!(MatchRules::default(), rules(60, 2));
    for seconds in [0, 30, 60, 120] {
        for wins in 1..=3 {
            let value = rules(seconds, wins);
            assert!(value.validate().is_ok());
            assert_eq!(value.normalized(), value);
            assert_eq!(value.timer_ticks(), u32::from(seconds) * TICK_RATE);
            let json = serde_json::to_string(&value).unwrap();
            assert_eq!(serde_json::from_str::<MatchRules>(&json).unwrap(), value);
        }
    }
    for invalid in [
        rules(1, 2),
        rules(99, 2),
        rules(60, 0),
        rules(60, 4),
        rules(u16::MAX, 255),
    ] {
        assert!(invalid.validate().is_err());
        assert_eq!(invalid.normalized(), MatchRules::default());
        assert_eq!(Match::with_rules(invalid).rules, MatchRules::default());
    }
    assert!(serde_json::from_str::<MatchRules>(
        r#"{"round_seconds":30,"wins_required":1,"extra":true}"#
    )
    .is_err());
    assert!(serde_json::from_str::<MatchRules>(r#"{"round_seconds":30}"#).is_err());
}

#[test]
fn thirty_second_round_expires_on_exact_gameplay_tick() {
    let mut game = Match::with_rules(rules(30, 1));
    step(&mut game, 90);
    assert_eq!(game.phase, Phase::Fighting);
    game.fighters[1].hp -= 1;
    step(&mut game, 30 * TICK_RATE - 1);
    assert_eq!(game.time_left, 1);
    assert_eq!(game.phase, Phase::Fighting);
    step(&mut game, 1);
    assert_eq!(game.time_left, 0);
    assert_eq!(game.wins, [1, 0]);
    assert_eq!(
        game.phase,
        Phase::RoundEnd {
            ticks: 120,
            winner: Some(0)
        }
    );
    step(&mut game, 120);
    assert_eq!(game.phase, Phase::MatchEnd { winner: 0 });
}

#[test]
fn two_minute_round_expires_after_all_7200_gameplay_ticks() {
    let mut game = Match::with_rules(rules(120, 1));
    step(&mut game, 90 + 120 * TICK_RATE - 1);
    assert_eq!(game.phase, Phase::Fighting);
    assert_eq!(game.time_left, 1);
    step(&mut game, 1);
    assert_eq!(game.time_left, 0);
    assert!(matches!(game.phase, Phase::RoundEnd { winner: None, .. }));
}

#[test]
fn unlimited_round_keeps_fighting_and_ko_still_ends_it() {
    let mut game = Match::with_rules(rules(0, 1));
    step(&mut game, 90 + 120 * TICK_RATE);
    assert_eq!(game.phase, Phase::Fighting);
    assert_eq!(game.time_left, 0);
    game.fighters[0].hp = 0;
    step(&mut game, 1);
    assert_eq!(game.wins, [0, 1]);
    step(&mut game, 120);
    assert_eq!(game.phase, Phase::MatchEnd { winner: 1 });
}

#[test]
fn first_to_three_preserves_rules_and_resets_timer_between_rounds() {
    let selected = rules(120, 3);
    let mut game = Match::with_rules(selected);
    for round in 1..=3 {
        step(&mut game, if round == 1 { 90 } else { 75 });
        assert_eq!(game.phase, Phase::Fighting);
        assert_eq!(game.time_left, 120 * TICK_RATE);
        game.fighters[1].hp = 0;
        step(
            &mut game,
            1 + if round < 3 {
                Match::ROUND_RESULT_TICKS
            } else {
                Match::MATCH_RESULT_TICKS
            } as u32,
        );
        assert_eq!(game.rules, selected);
        assert_eq!(game.wins, [round as u8, 0]);
        if round < 3 {
            assert_eq!(game.round, round + 1);
            assert_eq!(game.phase, Phase::Intro(75));
            assert_eq!(game.time_left, 120 * TICK_RATE);
        } else {
            assert_eq!(game.phase, Phase::MatchEnd { winner: 0 });
        }
    }
}

#[test]
fn snapshots_restore_rules_and_replay_round_transition_exactly() {
    let mut game = Match::with_rules(rules(30, 3));
    game.phase = Phase::Fighting;
    game.fighters[1].hp = 0;
    step(&mut game, 1);
    let snapshot = Snapshot::capture(&game);
    let mut restored = snapshot.restore();
    assert_eq!(restored.rules, rules(30, 3));
    step(&mut game, Match::ROUND_RESULT_TICKS as u32 + 75 + 10);
    step(&mut restored, Match::ROUND_RESULT_TICKS as u32 + 75 + 10);
    assert_eq!(Snapshot::capture(&game), Snapshot::capture(&restored));
    assert_eq!(restored.time_left, 30 * TICK_RATE - 10);
    let other = Match::with_rules(rules(60, 3));
    assert_ne!(
        Snapshot::capture(&other),
        Snapshot::capture(&Match::with_rules(rules(30, 3)))
    );
}
