use super::*;
#[test]
fn invite_extension_is_available_only_once_for_waiting_host() {
    let mut online = Online {
        room_deadline: Some(600.0),
        outbox: Some(Default::default()),
        ..Default::default()
    };
    assert!(online.can_extend_invite());
    online.local_player = 1;
    assert!(!online.can_extend_invite());
    online.local_player = 0;
    online.hello_sent = true;
    assert!(!online.can_extend_invite());
    online.hello_sent = false;
    online.extend_invite();
    assert!(!online.can_extend_invite());
    assert_eq!(online.room_seconds_left(0.0), Some(600));
    online.leave();
    assert!(!online.can_extend_invite());
    assert!(!online.room_extended);
}

#[test]
fn early_peer_hello_cannot_send_ready_before_local_hello() {
    let mut online = Online {
        agreement: Some(Agreement::new(PlayerOffer::default(), 0)),
        ..Default::default()
    };
    let hello = serde_json::to_string(&Message::Hello {
        build: env!("CF_BUILD_HASH").into(),
        rules: env!("CF_RULES_HASH").into(),
        input_version: creator_fighter::replay::INPUT_FORMAT_VERSION,
        player: PlayerOffer::default(),
    })
    .unwrap();
    online.receive(true, &hello, 1.0).unwrap();
    assert!(online.agreement.as_ref().unwrap().remote.is_some());
    assert!(!online.can_ready());
    online.ready();
    assert!(!online.local_ready());
    assert!(!online.active());
    assert!(online.error.is_none());
    assert_eq!(online.game().unwrap().tick, 0);
}

#[test]
fn host_stage_survives_guest_preferences_and_ready_validates_before_mutation() {
    let host = PlayerOffer {
        stage: "arena-two".into(),
        ..Default::default()
    };
    let guest = PlayerOffer::default();
    for role in 0..2 {
        let (local, remote) = if role == 0 {
            (host.clone(), guest.clone())
        } else {
            (guest.clone(), host.clone())
        };
        let mut online = Online {
            local_player: role,
            agreement: Some(Agreement::new(local, role)),
            ..Default::default()
        };
        let hello = serde_json::to_string(&Message::Hello {
            build: env!("CF_BUILD_HASH").into(),
            rules: env!("CF_RULES_HASH").into(),
            input_version: creator_fighter::replay::INPUT_FORMAT_VERSION,
            player: remote,
        })
        .unwrap();
        online.receive(true, &hello, 1.0).unwrap();
        assert_eq!(online.stage_id(), "arena-two");
        assert_eq!(online.telemetry()["stage"], "arena-two");
        for (settings, stage) in [
            (host.settings, "arena-one"),
            (host.settings, "unknown-stage"),
            (
                creator_fighter::MatchRules {
                    round_seconds: 30,
                    wins_required: 1,
                },
                "arena-two",
            ),
        ] {
            let ready = serde_json::to_string(&Message::Ready {
                fighters: ["striker".into(), "striker".into()],
                epoch: 0,
                revisions: [0, 0],
                settings,
                stage: stage.into(),
            })
            .unwrap();
            assert!(online.receive(true, &ready, 2.0).is_err());
            assert!(!online.agreement.as_ref().unwrap().remote_ready);
            assert!(!online.local_ready());
            assert!(!online.active());
            assert_eq!(online.stage_id(), "arena-two");
            assert_eq!(online.game().unwrap().tick, 0);
        }
        online.agreement.as_mut().unwrap().accept_local().unwrap();
        let ready = serde_json::to_string(&Message::Ready {
            fighters: ["striker".into(), "striker".into()],
            epoch: 0,
            revisions: [0, 0],
            settings: host.settings,
            stage: host.stage.clone(),
        })
        .unwrap();
        online.receive(true, &ready, 2.0).unwrap();
        assert!(online.active());
        assert_eq!(online.stage_id(), "arena-two");
        assert!(online.receive(true, &ready, 2.0).is_err());
    }
}

#[test]
fn ready_wire_requires_stage_and_rejects_unknown_fields_or_wrong_channels() {
    let ready = serde_json::to_value(Message::Ready {
        fighters: ["striker".into(), "striker".into()],
        epoch: 0,
        revisions: [0, 0],
        settings: Default::default(),
        stage: "arena-one".into(),
    })
    .unwrap();
    let mut missing = ready.clone();
    missing.as_object_mut().unwrap().remove("stage");
    assert!(serde_json::from_value::<Message>(missing).is_err());
    let mut unknown = ready.clone();
    unknown["extra"] = true.into();
    assert!(serde_json::from_value::<Message>(unknown).is_err());
    let mut online = Online::default();
    assert!(online
        .receive(false, &ready.to_string(), 1.0)
        .unwrap_err()
        .contains("channel"));
}

#[test]
fn unsupported_local_stage_fails_before_opening_transport() {
    let mut online = Online::default();
    let profile = crate::profile::PlayerSettings {
        stage: "unknown-stage".into(),
        ..Default::default()
    };
    online.open("", 1.0, &profile);
    assert!(online.transport.is_none());
    assert!(!online.connecting());
    assert!(!online.active());
    assert!(online.error.unwrap().contains("unsupported stage"));
}
