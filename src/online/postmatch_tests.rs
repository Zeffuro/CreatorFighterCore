use super::*;
use creator_fighter::{replay::Snapshot, MatchRules, Phase};

fn pair() -> [Online; 2] {
    let rules = MatchRules {
        round_seconds: 30,
        wins_required: 1,
    };
    std::array::from_fn(|role| {
        let local = PlayerOffer {
            name: format!("Player{role}"),
            settings: rules,
            ..Default::default()
        };
        let remote = PlayerOffer {
            name: format!("Player{}", 1 - role),
            settings: rules,
            ..Default::default()
        };
        let mut agreement = Agreement::new(local.clone(), role);
        agreement.receive_offer(remote).unwrap();
        Online {
            local_player: role,
            room: "retained-room".into(),
            hello_sent: true,
            offer: local,
            agreement: Some(agreement),
            rollback: Some(Rollback::with_rules(role, rules).unwrap()),
            outbox: Some(Default::default()),
            ..Default::default()
        }
    })
}

#[test]
fn mixed_characters_survive_result_lobby_and_next_ready_epoch() {
    use creator_fighter::CharacterId;
    let mut peers = pair();
    let mut host = preferences(&peers[0]);
    host.fighters[0] = "powerhouse".into();
    peers[0].update_offer(&host).unwrap();
    pump(&mut peers);
    for peer in &peers {
        assert_eq!(
            peer.game()
                .unwrap()
                .fighters
                .each_ref()
                .map(|fighter| fighter.character),
            [CharacterId::Powerhouse, CharacterId::Striker]
        );
    }
    play_to_result(&mut peers, false);
    peers[0].request_lobby().unwrap();
    pump(&mut peers);
    assert!(peers
        .iter()
        .all(|peer| !peer.active() && !peer.local_ready()));
    for peer in &peers {
        assert_eq!(
            peer.game().unwrap().fighters[0].character,
            CharacterId::Powerhouse
        );
    }
    let mut guest = preferences(&peers[1]);
    guest.fighters[0] = "powerhouse".into();
    peers[1].update_offer(&guest).unwrap();
    pump(&mut peers);
    peers[0].ready();
    peers[1].ready();
    pump(&mut peers);
    for peer in &peers {
        assert!(peer.active());
        assert_eq!(
            peer.game()
                .unwrap()
                .fighters
                .each_ref()
                .map(|fighter| fighter.character),
            [CharacterId::Powerhouse; 2]
        );
    }
}

fn pump(peers: &mut [Online; 2]) {
    for _ in 0..32 {
        let mut delivered = 0;
        for sender in 0..2 {
            let messages =
                std::mem::take(&mut *peers[sender].outbox.as_ref().unwrap().borrow_mut());
            delivered += messages.len();
            for (control, data) in messages {
                peers[1 - sender].receive(control, &data, 1.0).unwrap();
            }
        }
        for peer in &mut *peers {
            peer.progress_lobby().unwrap();
        }
        if delivered == 0 {
            return;
        }
    }
    panic!("control-message exchange must remain bounded");
}

fn deliver(peer: &mut Online, message: Message, control: bool) -> Result<(), String> {
    peer.receive(control, &serde_json::to_string(&message).unwrap(), 1.0)
}

fn preferences(peer: &Online) -> crate::profile::PlayerSettings {
    let offer = &peer.agreement.as_ref().unwrap().local;
    crate::profile::PlayerSettings {
        names: [offer.name.clone(), String::new()],
        rules: offer.settings,
        stage: offer.stage.clone(),
        ..Default::default()
    }
}

fn play_to_result(peers: &mut [Online; 2], stop_before_transition: bool) {
    peers[0].ready();
    peers[1].ready();
    pump(peers);
    assert!(peers.iter_mut().all(Online::take_started));
    for _ in 0..2500 {
        let host = peers[0].game().unwrap();
        let fighting = host.phase == Phase::Fighting;
        let distance = (host.fighters[0].x - host.fighters[1].x).abs();
        let input = Input {
            right: fighting && distance > 60.0,
            light: fighting && distance <= 60.0 && host.fighters[1].hp == creator_fighter::MAX_HP,
            ..Default::default()
        };
        peers[0].step(input).unwrap();
        peers[1].step(Input::default()).unwrap();
        pump(peers);
        if stop_before_transition {
            if peers.iter().all(|peer| {
                matches!(
                    peer.confirmed_game().unwrap().phase,
                    Phase::RoundEnd { ticks: 1, .. }
                )
            }) {
                return;
            }
        } else if peers.iter().all(Online::confirmed_match_end) {
            return;
        }
    }
    panic!("ordinary movement, damage and timeout must reach the bounded result fixture");
}

#[test]
fn crossed_result_requests_retain_the_room_and_require_new_ready_from_both() {
    let mut peers = pair();
    assert!(peers[0].request_lobby().is_err());
    play_to_result(&mut peers, false);
    let connections = peers
        .each_ref()
        .map(|peer| peer.outbox.as_ref().unwrap() as *const _ as usize);
    peers[0].request_lobby().unwrap();
    peers[1].request_lobby().unwrap();
    pump(&mut peers);
    for (role, peer) in peers.iter_mut().enumerate() {
        assert_eq!(peer.session.epoch, 1);
        assert_eq!(peer.room, "retained-room");
        assert_eq!(
            peer.outbox.as_ref().unwrap() as *const _ as usize,
            connections[role]
        );
        assert!(peer.hello_sent && peer.can_edit_lobby() && peer.can_ready());
        assert!(!peer.active() && !peer.local_ready());
        assert_eq!(peer.game().unwrap().tick, 0);
        assert!(peer.take_returned_to_lobby());
        assert!(!peer.take_returned_to_lobby());
        peer.request_lobby().unwrap();
        assert_eq!(peer.session.epoch, 1);
    }
    peers[0].ready();
    pump(&mut peers);
    assert!(peers.iter().all(|peer| !peer.active()));
    assert!(!peers[0].can_edit_lobby());
    peers[1].ready();
    pump(&mut peers);
    assert!(peers.iter().all(Online::active));
    assert!(peers.iter_mut().all(Online::take_started));
    assert!(peers.iter_mut().all(|peer| !peer.take_started()));
}

#[test]
fn guest_requests_are_host_coordinated_and_final_inputs_bridge_a_lagging_guest() {
    let mut peers = pair();
    play_to_result(&mut peers, false);
    peers[1].request_lobby().unwrap();
    peers[1].request_lobby().unwrap();
    assert!(peers[1].postmatch_pending());
    assert_eq!(peers[1].outbox.as_ref().unwrap().borrow().len(), 1);
    pump(&mut peers);
    assert!(peers
        .iter()
        .all(|peer| peer.session.epoch == 1 && !peer.active()));

    let mut lagged = pair();
    play_to_result(&mut lagged, true);
    lagged[0].step(Input::default()).unwrap();
    pump(&mut lagged);
    assert!(lagged[0].confirmed_match_end());
    assert!(!lagged[1].confirmed_match_end());
    lagged[0].request_lobby().unwrap();
    pump(&mut lagged);
    assert_eq!(lagged[1].session.pending_next, Some(1));
    assert!(lagged[1].active() && !lagged[1].can_ready());
    let mut changed = preferences(&lagged[0]);
    changed.stage = "arena-two".into();
    changed.rules.wins_required = 3;
    lagged[0].update_offer(&changed).unwrap();
    lagged[0].ready();
    pump(&mut lagged);
    assert_eq!(lagged[1].session.deferred.len(), 2);
    lagged[1].step(Input::default()).unwrap();
    pump(&mut lagged);
    assert_eq!(lagged[1].session.epoch, 1);
    assert!(lagged[1].session.deferred.is_empty());
    assert!(lagged[1].can_ready());
    assert!(!lagged[1].active());
    assert_eq!(lagged[1].stage_id(), "arena-two");
    assert_eq!(lagged[1].game().unwrap().rules.wins_required, 3);
    assert!(lagged[1].agreement.as_ref().unwrap().remote_ready);
    lagged[1].ready();
    pump(&mut lagged);
    assert!(lagged.iter().all(Online::active));
    assert!(lagged.iter().all(|peer| peer.game().unwrap().tick == 0));
}

#[test]
fn offer_revisions_prevent_ready_on_stale_selections_and_keep_host_authority() {
    let mut peers = pair();
    peers[0].ready();
    let mut guest = preferences(&peers[1]);
    guest.names[0] = "New guest".into();
    guest.stage = "arena-two".into();
    guest.rules.wins_required = 3;
    peers[1].update_offer(&guest).unwrap();
    peers[1].ready();
    pump(&mut peers);
    assert!(peers.iter().all(|peer| !peer.active()));
    assert!(!peers[0].local_ready());
    assert_eq!(peers[0].session.revisions, [0, 1]);
    assert_eq!(peers[1].session.revisions, [0, 1]);
    assert_eq!(peers[0].stage_id(), "arena-one");
    assert_eq!(peers[1].match_rules().wins_required, 1);
    assert_eq!(peers[0].player_names()[1], "New guest");
    let mut host = preferences(&peers[0]);
    host.stage = "arena-two".into();
    host.rules.round_seconds = 120;
    peers[0].update_offer(&host).unwrap();
    pump(&mut peers);
    assert!(peers
        .iter()
        .all(|peer| !peer.local_ready() && !peer.agreement.as_ref().unwrap().remote_ready));
    assert!(peers
        .iter()
        .all(|peer| peer.stage_id() == "arena-two"
            && peer.game().unwrap().rules.round_seconds == 120));
    peers[0].ready();
    assert!(peers[0].update_offer(&host).is_err());
    pump(&mut peers);
    peers[1].ready();
    pump(&mut peers);
    assert!(peers.iter().all(Online::active));
    assert!(peers[0].update_offer(&host).is_err());
}

#[test]
fn stale_epoch_packets_cannot_poison_the_fresh_match_and_future_packets_fail_closed() {
    let mut peers = pair();
    play_to_result(&mut peers, false);
    peers[0].request_lobby().unwrap();
    pump(&mut peers);
    peers[0].ready();
    peers[1].ready();
    pump(&mut peers);
    let before = Snapshot::capture(peers[0].game().unwrap());
    for message in [
        Message::Inputs {
            epoch: 0,
            frames: vec![(u64::MAX, u16::MAX)],
        },
        Message::Check {
            epoch: 0,
            tick: u64::MAX,
            hash: "not-a-hash".into(),
        },
        Message::Ready {
            fighters: ["striker".into(), "striker".into()],
            epoch: 0,
            revisions: [u32::MAX; 2],
            settings: MatchRules {
                round_seconds: 99,
                wins_required: 0,
            },
            stage: "unknown".into(),
        },
        Message::LobbyRequest {
            epoch: 0,
            frames: Vec::new(),
        },
    ] {
        let control = !matches!(message, Message::Inputs { .. });
        deliver(&mut peers[0], message, control).unwrap();
    }
    assert_eq!(Snapshot::capture(peers[0].game().unwrap()), before);
    assert!(peers[0].remote_checks.is_empty());
    assert!(deliver(
        &mut peers[0],
        Message::Inputs {
            epoch: 2,
            frames: Vec::new()
        },
        false
    )
    .is_err());
    assert!(deliver(
        &mut peers[0],
        Message::LobbyNext {
            epoch: 2,
            frames: Vec::new()
        },
        true
    )
    .is_err());
    assert!(deliver(
        &mut peers[1],
        Message::LobbyNext {
            epoch: 3,
            frames: Vec::new()
        },
        true
    )
    .is_err());
    deliver(
        &mut peers[1],
        Message::LobbyNext {
            epoch: 1,
            frames: Vec::new(),
        },
        true,
    )
    .unwrap();
    assert!(peers[1].active());
    peers[0].step(Input::default()).unwrap();
    peers[1].step(Input::default()).unwrap();
    pump(&mut peers);
    deliver(
        &mut peers[0],
        Message::Inputs {
            epoch: 0,
            frames: vec![(u64::MAX, 0)],
        },
        false,
    )
    .unwrap();
    peers[0].step(Input::default()).unwrap();
    peers[1].step(Input::default()).unwrap();
    pump(&mut peers);
    assert_eq!(peers[0].game().unwrap().tick, 2);
    assert_eq!(
        Snapshot::capture(peers[0].game().unwrap()),
        Snapshot::capture(peers[1].game().unwrap())
    );
}

#[test]
fn invalid_offer_and_ready_revisions_are_atomic_and_edit_locks_are_explicit() {
    let mut peers = pair();
    let original = peers[0].agreement.as_ref().unwrap().remote.clone();
    let invalid = PlayerOffer {
        stage: "unknown-stage".into(),
        ..Default::default()
    };
    assert!(deliver(
        &mut peers[0],
        Message::Offer {
            epoch: 0,
            revision: 1,
            player: invalid
        },
        true
    )
    .is_err());
    assert_eq!(peers[0].agreement.as_ref().unwrap().remote, original);
    assert_eq!(peers[0].session.revisions, [0, 0]);
    let current = original.unwrap();
    assert!(deliver(
        &mut peers[0],
        Message::Offer {
            epoch: 0,
            revision: 2,
            player: current.clone()
        },
        true
    )
    .is_err());
    deliver(
        &mut peers[0],
        Message::Offer {
            epoch: 0,
            revision: 0,
            player: current,
        },
        true,
    )
    .unwrap();
    let bad_ready = Message::Ready {
        fighters: ["striker".into(), "striker".into()],
        epoch: 0,
        revisions: [1, 0],
        settings: peers[0].match_rules(),
        stage: "arena-one".into(),
    };
    assert!(deliver(&mut peers[0], bad_ready, true).is_err());
    assert!(!peers[0].agreement.as_ref().unwrap().remote_ready);
    let mut invalid_local = preferences(&peers[0]);
    invalid_local.stage = "unknown-stage".into();
    assert!(peers[0].update_offer(&invalid_local).is_err());
    assert!(peers[0].outbox.as_ref().unwrap().borrow().is_empty());
    assert!(deliver(
        &mut peers[0],
        Message::LobbyRequest {
            epoch: 0,
            frames: Vec::new()
        },
        true
    )
    .is_err());
    assert!(deliver(
        &mut peers[1],
        Message::LobbyNext {
            epoch: 1,
            frames: Vec::new()
        },
        true
    )
    .is_err());
}
