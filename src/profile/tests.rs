use super::*;

#[test]
fn powerhouse_profiles_round_trip_without_becoming_striker() {
    let settings = PlayerSettings {
        fighters: ["powerhouse".into(), "striker".into()],
        ..Default::default()
    }
    .normalized();
    assert_eq!(
        settings.characters(),
        [
            creator_fighter::CharacterId::Powerhouse,
            creator_fighter::CharacterId::Striker
        ]
    );
    assert_eq!(decode(&encode(&settings)).unwrap(), settings);
    assert!(PLAYABLE_FIGHTERS.contains(&"powerhouse"));
}

#[test]
fn names_are_bounded_printable_and_canonical() {
    assert_eq!(sanitize_name("  Zoë   <3\n "), "Zoë <3");
    assert_eq!(sanitize_name("abcdefghijklmnopXYZ"), "abcdefghijklmnop");
    assert_eq!(sanitize_name("\u{202e}Alice\0"), "Alice");
}

#[test]
fn old_character_choices_fall_back_without_losing_names() {
    let settings = PlayerSettings {
        names: ["Sister".into(), "Player".into()],
        fighters: ["unavailable".into(), "striker".into()],
        rules: MatchRules {
            round_seconds: 99,
            wins_required: 3,
        },
        ..Default::default()
    }
    .normalized();
    assert_eq!(settings.names[0], "Sister");
    assert_eq!(settings.names[1], "Player");
    assert_eq!(settings.fighters[0], "striker");
    assert_eq!(settings.fighters[1], "striker");
    assert_eq!(settings.rules.round_seconds, 120);
    assert_eq!(settings.rules.wins_required, 3);
    assert_eq!(
        serde_json::from_str::<PlayerSettings>(&serde_json::to_string(&settings).unwrap()).unwrap(),
        settings
    );
}

#[test]
fn saved_legacy_timer_migrates_without_resetting_profile() {
    let json = r#"{"names":["Zoë","Sister"],"fighters":["striker","striker"],"rules":{"round_seconds":99,"wins_required":1}}"#;
    let settings = serde_json::from_str::<PlayerSettings>(json)
        .unwrap()
        .normalized();
    assert_eq!(settings.names, ["Zoë", "Sister"]);
    assert_eq!(settings.fighters, ["striker", "striker"]);
    assert_eq!(settings.rules.round_seconds, 120);
    assert_eq!(settings.rules.wins_required, 1);
    assert_eq!(settings.clone().normalized(), settings);
}

#[test]
fn stored_v1_and_v2_profiles_preserve_existing_fields() {
    for version in [1, 2] {
        let json = serde_json::json!({"version": version, "settings": {
            "names": ["Zoë", "Sister"], "fighters": ["striker", "striker"],
            "rules": {"round_seconds": 99, "wins_required": 3}, "future_preference": {"any": true}
        }});
        let settings = decode(&json.to_string()).unwrap().normalized();
        assert_eq!(settings.names, ["Zoë", "Sister"]);
        assert_eq!(settings.rules.round_seconds, 120);
        assert_eq!(settings.rules.wins_required, 3);
        assert_eq!(settings.language, "nl");
        assert_eq!(settings.stage, "arena-one");
        assert_eq!(decode(&encode(&settings)).unwrap(), settings);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&encode(&settings)).unwrap()["version"],
            2
        );
    }
}

#[test]
fn language_and_stage_are_normalized_without_changing_identity() {
    let settings = PlayerSettings {
        names: ["Alice".into(), "Bob".into()],
        language: " EN ".into(),
        stage: " ARENA-ONE ".into(),
        ..Default::default()
    }
    .normalized();
    assert_eq!(settings.language, "en");
    assert_eq!(settings.stage, "arena-one");
    assert_eq!(settings.names, ["Alice", "Bob"]);
    for stage in ["", "../arena", "🎮", &"x".repeat(49)] {
        let settings = PlayerSettings {
            language: "unsupported".into(),
            stage: stage.into(),
            ..Default::default()
        }
        .normalized();
        assert_eq!(settings.stage, "arena-one");
        assert_eq!(settings.language, "nl");
    }
    let settings = PlayerSettings {
        stage: "custom-stage-42".into(),
        ..Default::default()
    }
    .normalized();
    assert_eq!(settings.stage, "custom-stage-42");
}

#[test]
fn unsupported_or_corrupt_wrappers_are_rejected() {
    for json in [
        "not json",
        r#"{"version":3,"settings":{}}"#,
        r#"{"version":2,"settings":{"names":42}}"#,
    ] {
        assert!(decode(json).is_none());
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn scratch(name: &str) -> std::path::PathBuf {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".tools/profile-tests");
    std::fs::create_dir_all(&root).unwrap();
    loop {
        let path = root.join(format!(
            "{}-{}-{}",
            name,
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        match std::fs::create_dir(&path) {
            Ok(()) => return path,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => panic!("Cannot create profile fixture: {error}"),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn native_migration_preserves_legacy_and_never_overrides_canonical() {
    let directory = scratch("migration");
    let legacy = directory.join("match-settings.json");
    let canonical = directory.join("profile/player-settings.json");
    let old = PlayerSettings {
        names: ["Legacy".into(), "Player".into()],
        ..Default::default()
    };
    std::fs::write(&legacy, encode(&old)).unwrap();
    assert_eq!(
        decode(&storage::load(&canonical, Some(&legacy)).unwrap()).unwrap(),
        old
    );
    let current = PlayerSettings {
        names: ["Current".into(), "Player".into()],
        language: "en".into(),
        ..Default::default()
    };
    storage::save(&canonical, &encode(&current)).unwrap();
    assert_eq!(
        decode(&storage::load(&canonical, Some(&legacy)).unwrap()).unwrap(),
        current
    );
    assert_eq!(std::fs::read_to_string(&legacy).unwrap(), encode(&old));
    std::fs::write(&canonical, "invalid current profile").unwrap();
    assert_eq!(
        storage::load(&canonical, Some(&legacy)).as_deref(),
        Some("invalid current profile")
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn native_atomic_save_replaces_and_write_failures_preserve_previous_files() {
    let directory = scratch("atomic");
    let path = directory.join("player-settings.json");
    storage::save(&path, "first").unwrap();
    storage::save(&path, "second").unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "second");
    assert!(storage::save(&path.join("not-a-directory"), "bad").is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "second");
    let occupied = directory.join("occupied");
    std::fs::create_dir(&occupied).unwrap();
    let preserved = occupied.join("keep");
    std::fs::write(&preserved, "keep").unwrap();
    assert!(storage::save(&occupied, "bad").is_err());
    assert_eq!(std::fs::read_to_string(&preserved).unwrap(), "keep");
}

#[test]
fn removed_stage_and_unknown_prompt_style_keep_other_preferences() {
    let settings = PlayerSettings {
        stage: "retired-arena".into(),
        controller_prompts: "unknown".into(),
        names: ["Alice".into(), "Bob".into()],
        ..Default::default()
    }
    .normalized();
    assert_eq!(settings.stage, "arena-one");
    assert_eq!(settings.controller_prompts, "auto");
    assert_eq!(settings.names[0], "Alice");
    let settings = PlayerSettings {
        controller_prompts: "playstation".into(),
        ..settings
    };
    assert_eq!(decode(&encode(&settings)).unwrap(), settings);
}
