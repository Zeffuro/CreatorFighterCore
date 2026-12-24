use super::*;
use creator_fighter::CharacterId;

#[test]
fn hello_and_ready_preserve_the_ordered_mixed_character_selection() {
    let host = PlayerOffer {
        fighter: "powerhouse".into(),
        name: "Host".into(),
        ..Default::default()
    };
    let guest = PlayerOffer {
        name: "Guest".into(),
        ..Default::default()
    };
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
        let hello = Message::Hello {
            build: env!("CF_BUILD_HASH").into(),
            rules: env!("CF_RULES_HASH").into(),
            input_version: creator_fighter::replay::INPUT_FORMAT_VERSION,
            player: remote,
        };
        online
            .receive(true, &serde_json::to_string(&hello).unwrap(), 1.0)
            .unwrap();
        assert_eq!(
            online
                .game()
                .unwrap()
                .fighters
                .each_ref()
                .map(|fighter| fighter.character),
            [CharacterId::Powerhouse, CharacterId::Striker]
        );
        online.agreement.as_mut().unwrap().accept_local().unwrap();
        let wrong = Message::Ready {
            epoch: 0,
            revisions: [0, 0],
            settings: host.settings,
            stage: host.stage.clone(),
            fighters: ["striker".into(), "powerhouse".into()],
        };
        assert!(online
            .receive(true, &serde_json::to_string(&wrong).unwrap(), 2.0)
            .is_err());
        assert!(!online.agreement.as_ref().unwrap().remote_ready);
        let correct = Message::Ready {
            epoch: 0,
            revisions: [0, 0],
            settings: host.settings,
            stage: host.stage.clone(),
            fighters: ["powerhouse".into(), "striker".into()],
        };
        online
            .receive(true, &serde_json::to_string(&correct).unwrap(), 2.0)
            .unwrap();
        assert!(online.active());
    }
}

#[test]
fn changing_a_character_requires_fresh_ready_and_rebuilds_the_lobby_simulation() {
    let mut agreement = Agreement::new(PlayerOffer::default(), 0);
    agreement.receive_offer(PlayerOffer::default()).unwrap();
    agreement.accept_local().unwrap();
    agreement
        .accept_remote(Default::default(), "arena-one")
        .unwrap();
    assert!(agreement.both_ready());
    agreement
        .update_local(PlayerOffer {
            fighter: "powerhouse".into(),
            ..Default::default()
        })
        .unwrap();
    assert!(!agreement.both_ready());
    assert_eq!(
        agreement.characters(),
        [CharacterId::Powerhouse, CharacterId::Striker]
    );
    agreement.update_local(PlayerOffer::default()).unwrap();
    let mut online = Online {
        agreement: Some(agreement),
        hello_sent: true,
        outbox: Some(Default::default()),
        ..Default::default()
    };
    let settings = crate::profile::PlayerSettings {
        fighters: ["powerhouse".into(), "powerhouse".into()],
        ..Default::default()
    };
    online.update_offer(&settings).unwrap();
    assert_eq!(
        online.game().unwrap().fighters[0].character,
        CharacterId::Powerhouse
    );
    assert!(!online.local_ready());
}
