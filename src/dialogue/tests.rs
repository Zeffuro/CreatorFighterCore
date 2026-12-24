use super::*;
use crate::{Match, Phase};

fn fixture() -> Value {
    serde_json::json!({
        "version": 1,
        "default": {
            "prefight": { "nl": ["basis"], "en": ["default"] },
            "victory": { "nl": ["gewonnen"], "en": ["won"] }
        },
        "fighters": {
            "striker": {
                "prefight": { "nl": ["maker", "maker twee"], "en": ["creator", "creator two"] },
                "opponents": {
                    "powerhouse": { "prefight": { "nl": ["spiegel"] } }
                }
            }
        }
    })
}

#[test]
fn embedded_dialogue_is_valid_for_both_players_and_languages() {
    let catalog = DialogueCatalog::default();
    for (i, fighter) in FIGHTER_IDS.iter().enumerate() {
        for event in [
            DialogueEvent::Prefight,
            DialogueEvent::Victory,
            DialogueEvent::Taunt,
        ] {
            for english in [false, true] {
                assert!(!catalog
                    .line(fighter, FIGHTER_IDS[1 - i], event, 9, english)
                    .is_empty());
            }
        }
    }
}

#[test]
fn opponent_creator_and_default_fallbacks_preserve_language_and_index() {
    let catalog = DialogueCatalog::from_json(&fixture().to_string()).unwrap();
    assert_eq!(
        catalog.line("striker", "powerhouse", DialogueEvent::Prefight, 3, true),
        "spiegel"
    );
    assert_eq!(
        catalog.line("striker", "other", DialogueEvent::Prefight, 3, true),
        "creator two"
    );
    assert_eq!(
        catalog.line("striker", "other", DialogueEvent::Victory, 0, false),
        "gewonnen"
    );
    assert_eq!(
        catalog.line("unknown", "other", DialogueEvent::Prefight, 0, true),
        "default"
    );
}

#[test]
fn invalid_external_catalogs_return_contextual_errors() {
    let mut value = fixture();
    value["default"]["prefight"]["nl"] = serde_json::json!([]);
    assert!(DialogueCatalog::from_json(&value.to_string())
        .unwrap_err()
        .contains("default.prefight.nl"));
    value = fixture();
    value["fighters"]["striker"]["prefight"]["en"] = serde_json::json!(["one"]);
    assert!(DialogueCatalog::from_json(&value.to_string())
        .unwrap_err()
        .contains("match"));
    value = fixture();
    value["fighters"]["striker"]["typo"] = Value::Bool(true);
    assert!(DialogueCatalog::from_json(&value.to_string())
        .unwrap_err()
        .contains("typo"));
    assert!(DialogueCatalog::from_json("{bad").is_err());
    assert!(DialogueCatalog::from_json("{\"version\":2}")
        .unwrap_err()
        .contains("version"));
}

#[test]
fn line_validation_counts_unicode_and_rejects_unreadable_values() {
    for line in [String::new(), " ".into(), "x\ny".into(), "é".repeat(141)] {
        let mut value = fixture();
        value["default"]["prefight"]["nl"] = serde_json::json!([line]);
        assert!(DialogueCatalog::from_json(&value.to_string()).is_err());
    }
    let mut value = fixture();
    value["default"]["prefight"]["nl"] = serde_json::json!(["é".repeat(140)]);
    assert!(DialogueCatalog::from_json(&value.to_string()).is_ok());
}

#[test]
fn prefight_alternates_and_blocks_only_its_fixed_steps() {
    let mut director = Director::new();
    let mut game = Match::new();
    assert_eq!(director.active().unwrap().speaker, 0);
    for _ in 0..PREFIGHT_LINE_TICKS {
        director.step(&game);
        assert!(director.blocks_combat());
    }
    assert_eq!(director.active().unwrap().speaker, 1);
    assert_eq!(director.remaining_ticks(), PREFIGHT_LINE_TICKS);
    for _ in 0..PREFIGHT_LINE_TICKS {
        director.step(&game);
    }
    assert!(!director.blocks_combat());
    assert!(director.active().is_none());
    assert_eq!(game.tick, 0);
    game.phase = Phase::Fighting;
    director.step(&game);
    assert!(!director.blocks_combat());
}

#[test]
fn language_changes_immediately_without_resetting_the_bubble_timer() {
    let catalog = DialogueCatalog::default();
    let mut director = Director::new();
    director.step(&Match::new());
    let remaining = director.remaining_ticks();
    let dutch = director.line(&catalog, false).unwrap();
    let english = director.line(&catalog, true).unwrap();
    assert_ne!(dutch, english);
    assert_eq!(remaining, director.remaining_ticks());
}

#[test]
fn both_winners_trigger_once_through_match_end_then_expire() {
    for winner in 0..2 {
        let mut director = Director::new();
        let mut game = Match::new();
        game.phase = Phase::RoundEnd {
            ticks: 120,
            winner: Some(winner),
        };
        director.step(&game);
        assert_eq!(director.active().unwrap().speaker, winner);
        assert_eq!(director.active().unwrap().event, DialogueEvent::Victory);
        assert!(!director.blocks_combat());
        for _ in 0..119 {
            game.tick += 1;
            director.step(&game);
        }
        game.phase = Phase::MatchEnd { winner };
        game.tick += 1;
        director.step(&game);
        assert_eq!(director.remaining_ticks(), VICTORY_TICKS - 120);
        for _ in 0..VICTORY_TICKS {
            game.tick += 1;
            director.step(&game);
        }
        assert_eq!(director.active(), None);
        director.step(&game);
        assert_eq!(director.remaining_ticks(), 0);
    }
}

#[test]
fn draw_round_transition_and_rematch_clear_old_bubbles() {
    let mut director = Director::new();
    let mut game = Match::new();
    game.phase = Phase::RoundEnd {
        ticks: 120,
        winner: None,
    };
    director.step(&game);
    assert_eq!(director.active(), None);
    game.round = 2;
    game.phase = Phase::Intro(75);
    director.step(&game);
    assert_eq!(director.active(), None);
    game.phase = Phase::RoundEnd {
        ticks: 120,
        winner: Some(1),
    };
    director.step(&game);
    assert_eq!(director.active().unwrap().speaker, 1);
    director.reset();
    assert_eq!(director.active().unwrap().event, DialogueEvent::Prefight);
    assert_eq!(director.active().unwrap().speaker, 0);
    assert!(director.blocks_combat());
}

#[test]
fn actual_round_transition_removes_victory_and_tick_rewind_starts_prefight() {
    let mut director = Director::new();
    let mut game = Match::new();
    game.tick = 500;
    game.phase = Phase::RoundEnd {
        ticks: 1,
        winner: Some(0),
    };
    director.step(&game);
    game.step([crate::Input::default(); 2]);
    director.step(&game);
    assert_eq!(game.round, 2);
    assert!(director.active().is_none());
    game = Match::new();
    director.step(&game);
    assert!(director.blocks_combat());
    assert_eq!(director.active().unwrap().event, DialogueEvent::Prefight);
}

#[test]
fn legacy_catalogs_keep_working_and_taunt_lines_use_normal_fallbacks() {
    let mut source = fixture();
    let legacy = DialogueCatalog::from_json(&source.to_string()).unwrap();
    assert_eq!(
        legacy.line("unknown", "other", DialogueEvent::Taunt, 0, true),
        "Come on, show me!"
    );
    source["default"]["taunt"] = serde_json::json!({"nl": ["basis"], "en": ["base"]});
    source["fighters"]["striker"]["taunt"] =
        serde_json::json!({"nl": ["een", "twee"], "en": ["one", "two"]});
    source["fighters"]["striker"]["opponents"]["powerhouse"]["taunt"] =
        serde_json::json!({"nl": ["spiegel"]});
    let catalog = DialogueCatalog::from_json(&source.to_string()).unwrap();
    assert_eq!(
        catalog.line("striker", "other", DialogueEvent::Taunt, 3, true),
        "two"
    );
    assert_eq!(
        catalog.line("striker", "powerhouse", DialogueEvent::Taunt, 0, true),
        "spiegel"
    );
    assert_eq!(
        catalog.line("unknown", "other", DialogueEvent::Taunt, 0, true),
        "base"
    );
}

#[test]
fn taunts_do_not_pause_combat_and_advance_only_with_confirmed_ticks() {
    let mut director = Director::new();
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    director.finish_intro();
    director.confirm_taunt(0);
    assert!(!director.blocks_combat());
    director.step(&game);
    director.step(&game);
    assert_eq!(director.remaining_ticks(), TAUNT_LINE_TICKS);
    game.tick += 1;
    director.step(&game);
    assert_eq!(director.remaining_ticks(), TAUNT_LINE_TICKS - 1);
    director.confirm_taunt(1);
    assert_eq!(director.active().unwrap().speaker, 1);
    director.confirm_taunt(1);
    assert_eq!(director.active().unwrap().line_index, 1);
    game.fighters[1].stun = 1;
    game.tick += 1;
    director.step(&game);
    assert_eq!(director.active(), None);
}

#[test]
fn taunt_cancellation_and_victory_priority_follow_actor_state() {
    for cancel in 0..4 {
        let mut director = Director::new();
        let mut game = Match::new();
        game.phase = Phase::Fighting;
        director.finish_intro();
        director.confirm_taunt(0);
        match cancel {
            0 => game.fighters[0].walking = true,
            1 => game.fighters[0].y = 1.0,
            2 => game.fighters[0].hp = 0,
            _ => {
                game.fighters[0].attack = Some(crate::Attack {
                    id: crate::AttackId::from_move(crate::Move::Light, crate::HitLevel::Mid),
                    kind: crate::Move::Light,
                    tick: 0,
                    connected: false,
                    confirmed_at: None,
                    level: crate::HitLevel::Mid,
                })
            }
        }
        director.step(&game);
        assert_eq!(director.active(), None);
    }
    let mut director = Director::new();
    let mut game = Match::new();
    director.finish_intro();
    game.phase = Phase::RoundEnd {
        ticks: 180,
        winner: Some(1),
    };
    game.hitstop = 10;
    director.step(&game);
    assert!(director.active().is_none());
    game.tick += 10;
    game.hitstop = 0;
    game.ko_slowdown = 20;
    director.step(&game);
    assert!(director.active().is_none());
    game.tick += 20;
    game.ko_slowdown = 0;
    director.step(&game);
    assert_eq!(director.active().unwrap().event, DialogueEvent::Victory);
    director.confirm_taunt(0);
    assert_eq!(director.active().unwrap().speaker, 1);
}

#[test]
fn powerhouse_prefight_exchange_keeps_call_and_response_in_both_slots() {
    let catalog = DialogueCatalog::default();
    for ids in [["powerhouse", "striker"], ["striker", "powerhouse"]] {
        let mut director = Director::with_catalog(ids, &catalog);
        let powerhouse = usize::from(ids[1] == "powerhouse");
        assert_eq!(director.active().unwrap().speaker, powerhouse);
        assert_eq!(director.line(&catalog, false), Some("Ben je klaar?"));
        let mut game = crate::Match::new();
        for _ in 0..PREFIGHT_LINE_TICKS {
            game.tick += 1;
            director.step(&game);
        }
        assert_eq!(director.active().unwrap().speaker, 1 - powerhouse);
        assert_eq!(director.line(&catalog, false), Some("Zeker weten."));
        assert_eq!(director.line(&catalog, true), Some("You bet."));
        director.reset();
        assert_eq!(director.active().unwrap().speaker, powerhouse);
    }
}

#[test]
fn prefight_speaker_preference_rejects_non_boolean_values() {
    let mut data: serde_json::Value =
        serde_json::from_str(include_str!("../../data/dialogue.json")).unwrap();
    data["fighters"]["powerhouse"]["opponents"]["striker"]["prefight_first"] =
        serde_json::json!("yes");
    assert!(DialogueCatalog::from_json(&data.to_string())
        .unwrap_err()
        .contains("must be boolean"));
}
