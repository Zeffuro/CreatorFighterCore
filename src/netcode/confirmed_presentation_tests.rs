use super::*;
use crate::{Move, Phase, MAX_HP};

fn ready(local_player: usize, spacing: f32) -> Rollback {
    let mut peer = Rollback::new(local_player).unwrap();
    peer.game.phase = Phase::Fighting;
    peer.game.fighters[local_player].x = 300.0;
    peer.game.fighters[1 - local_player].x = 300.0 + spacing;
    peer
}

fn light() -> Input {
    Input {
        light: true,
        ..Input::default()
    }
}

fn predict_light(peer: &mut Rollback) -> u64 {
    let contact = INPUT_DELAY + u64::from(Move::Light.startup());
    for frame in 0..=contact {
        let result = peer
            .advance(if frame == 0 {
                light()
            } else {
                Input::default()
            })
            .unwrap();
        assert!(result.advanced);
        assert!(
            result.events.is_empty(),
            "unconfirmed contact must not emit presentation events"
        );
    }
    contact
}

#[test]
fn snapshot_health_and_state_are_immutable_captured_views() {
    let mut game = Match::new();
    game.round = 7;
    game.fighters[0].hp = 432;
    game.fighters[1].hp = 876;
    game.fighters[1].stun = 5;
    game.events.push(Event::Taunt { player: 0 });
    let snapshot = Snapshot::capture(&game);
    let hash = checksum(&snapshot);
    game.round = 8;
    game.fighters[0].hp = 10;
    for _ in 0..20 {
        assert_eq!(snapshot.health(), (7, [432, 876]));
        assert_eq!(snapshot.state().round, 7);
        assert_eq!(snapshot.state().fighters[1].stun, 5);
        assert!(snapshot.state().events.is_empty());
        assert_eq!(Snapshot::capture(snapshot.state()), snapshot);
        assert_eq!(checksum(&snapshot), hash);
    }
    assert_eq!(snapshot.restore().fighters[0].hp, 432);
}

#[test]
fn predicted_ko_health_phase_and_stun_stay_hidden_through_guard_correction() {
    for role in 0..2 {
        let mut peer = ready(role, 60.0);
        peer.game.fighters[1 - role].hp = Move::Light.damage();
        assert!(peer.confirmed_health().is_none());
        assert!(peer.confirmed_game().is_none());
        let contact = predict_light(&mut peer);
        assert!(matches!(peer.game.phase, Phase::RoundEnd { .. }));
        assert_eq!(peer.game.fighters[1 - role].hp, 0);
        assert!(peer.game.fighters[1 - role].stun > 0);
        let confirmed = peer.confirmed_game().unwrap();
        assert_eq!(confirmed.phase, Phase::Fighting);
        assert_eq!(confirmed.fighters[1 - role].hp, Move::Light.damage());
        assert_eq!(confirmed.fighters[1 - role].stun, 0);
        assert_eq!(peer.confirmed_tick(), Some(INPUT_DELAY - 1));
        let before = Snapshot::capture(confirmed);
        let guard = pack_input(Input {
            guard: true,
            ..Input::default()
        });
        peer.receive(&[(contact, guard)]).unwrap();
        assert_eq!(peer.rollbacks(), 1);
        assert_eq!(
            Snapshot::capture(peer.confirmed_game().unwrap()),
            before,
            "out-of-order correction cannot move the confirmation frontier"
        );
        assert_eq!(peer.game.phase, Phase::Fighting);
        assert_eq!(peer.game.fighters[1 - role].hp, Move::Light.damage());
        let packet = (INPUT_DELAY..=contact)
            .map(|frame| (frame, if frame == contact { guard } else { 0 }))
            .collect::<Vec<_>>();
        peer.receive(&packet).unwrap();
        assert_eq!(peer.next_confirm, peer.game.tick);
        assert!(std::ptr::eq(peer.confirmed_game().unwrap(), peer.game()));
        let expected = peer.confirmed_health().unwrap();
        assert_eq!(expected.1[1 - role], Move::Light.damage());
        let mut effects = Vec::new();
        for _ in 0..24 {
            peer.receive(&packet).unwrap();
            effects.extend(peer.advance(Input::default()).unwrap().events);
            assert_eq!(peer.confirmed_health(), Some(expected));
        }
        assert!(peer.stalls() > 0);
        assert_eq!(
            effects
                .iter()
                .filter(|event| matches!(event, Event::Hit { blocked: true, .. }))
                .count(),
            1
        );
        assert!(!effects
            .iter()
            .any(|event| matches!(event, Event::Knockout { .. })));
    }
}

#[test]
fn authoritative_retreat_guards_a_predicted_tip_hit_without_presenting_damage() {
    for role in 0..2 {
        let mut peer = ready(role, 129.0);
        let contact = predict_light(&mut peer);
        assert!(
            peer.game.fighters[1 - role].hp < MAX_HP,
            "fixture must actually predict a tip hit"
        );
        assert_eq!(peer.confirmed_health(), Some((1, [MAX_HP; 2])));
        let retreat = pack_input(Input {
            right: true,
            ..Input::default()
        });
        peer.receive(
            &(INPUT_DELAY..=contact)
                .map(|frame| (frame, retreat))
                .collect::<Vec<_>>(),
        )
        .unwrap();
        assert_eq!(peer.game.fighters[1 - role].hp, MAX_HP);
        assert_eq!(peer.confirmed_health(), Some((1, [MAX_HP; 2])));
        assert!(peer.confirmed_game().unwrap().fighters[1 - role].blockstun);
        let effects = peer.advance(Input::default()).unwrap().events;
        assert_eq!(
            effects
                .iter()
                .filter(|event| matches!(event, Event::Hit { blocked: true, .. }))
                .count(),
            1
        );
        assert!(!effects
            .iter()
            .any(|event| matches!(event, Event::Hit { blocked: false, .. })));
    }
}

#[test]
fn real_damage_and_trades_publish_only_at_the_contact_confirmation_frontier() {
    for role in 0..2 {
        for trade in [false, true] {
            let mut peer = ready(role, 60.0);
            let mut baseline = peer.game.clone();
            let contact = predict_light(&mut peer);
            for frame in 0..=contact {
                let mut inputs = [Input::default(); 2];
                if frame == INPUT_DELAY {
                    inputs[role] = light();
                    if trade {
                        inputs[1 - role] = light();
                    }
                }
                baseline.step(inputs);
            }
            let packet = (INPUT_DELAY..contact)
                .map(|frame| {
                    (
                        frame,
                        if trade && frame == INPUT_DELAY {
                            pack_input(light())
                        } else {
                            0
                        },
                    )
                })
                .collect::<Vec<_>>();
            peer.receive(&packet).unwrap();
            assert_eq!(peer.next_confirm, contact);
            assert_eq!(peer.confirmed_game().unwrap().tick, contact);
            assert_eq!(
                peer.confirmed_health(),
                Some((1, [MAX_HP; 2])),
                "predicted contact after the frontier cannot affect either HP gauge"
            );
            assert_eq!(Snapshot::capture(peer.game()), Snapshot::capture(&baseline));
            peer.receive(&[(contact, 0)]).unwrap();
            assert!(std::ptr::eq(peer.confirmed_game().unwrap(), peer.game()));
            let hp = baseline.fighters.each_ref().map(|fighter| fighter.hp);
            assert_eq!(hp[1 - role], MAX_HP - Move::Light.damage());
            assert_eq!(
                hp[role],
                MAX_HP - if trade { Move::Light.damage() } else { 0 }
            );
            assert_eq!(peer.confirmed_health(), Some((1, hp)));
            assert_eq!(
                peer.confirmed_checksum(),
                Some((contact, checksum(&Snapshot::capture(&baseline))))
            );
            let effects = peer.advance(Input::default()).unwrap().events;
            assert_eq!(
                effects
                    .iter()
                    .filter(|event| matches!(event, Event::Hit { blocked: false, .. }))
                    .count(),
                if trade { 2 } else { 1 }
            );
            assert_eq!(peer.confirmed_game().unwrap().tick, contact + 1);
            assert!(!std::ptr::eq(peer.confirmed_game().unwrap(), peer.game()));
            for _ in 0..12 {
                peer.receive(&[(contact, 0)]).unwrap();
                assert_eq!(peer.confirmed_health(), Some((1, hp)));
                assert!(peer.advance(Input::default()).unwrap().events.is_empty());
            }
        }
    }
}

#[test]
fn confirmed_round_reset_restores_health_once_and_a_new_peer_has_no_old_frontier() {
    let mut peer = ready(0, 60.0);
    peer.game.fighters[1].hp = 1;
    let mut knockout_count = 0;
    while peer.game.round == 1 && peer.game.tick < 250 {
        let frame = peer.game.tick;
        peer.receive(&[(frame, 0)]).unwrap();
        let result = peer
            .advance(if frame == 0 {
                light()
            } else {
                Input::default()
            })
            .unwrap();
        knockout_count += result
            .events
            .iter()
            .filter(|event| matches!(event, Event::Knockout { .. }))
            .count();
        assert_eq!(
            peer.confirmed_health(),
            Some((
                peer.game.round,
                peer.game.fighters.each_ref().map(|fighter| fighter.hp)
            ))
        );
    }
    assert_eq!(knockout_count, 1);
    assert_eq!(peer.game.round, 2);
    assert_eq!(peer.confirmed_game().unwrap().phase, Phase::Intro(75));
    assert_eq!(peer.confirmed_health(), Some((2, [MAX_HP; 2])));
    let frame = peer.game.tick;
    peer.advance(Input::default()).unwrap();
    assert_eq!(peer.game.phase, Phase::Intro(74));
    assert_eq!(peer.confirmed_game().unwrap().phase, Phase::Intro(75));
    peer.receive(&[(frame, 0)]).unwrap();
    assert_eq!(peer.confirmed_game().unwrap().phase, Phase::Intro(74));
    let fresh = Rollback::new(0).unwrap();
    assert!(fresh.confirmed_health().is_none());
    assert!(fresh.confirmed_game().is_none());
}

#[test]
fn corrected_remote_taunts_emit_once_and_rejected_local_taunts_emit_nothing() {
    for role in 0..2 {
        let mut accepted = ready(role, 60.0);
        for _ in 0..=INPUT_DELAY {
            assert!(accepted
                .advance(Input::default())
                .unwrap()
                .events
                .is_empty());
        }
        assert_eq!(accepted.game.fighters[1 - role].taunt, 0);
        let taunt = pack_input(Input {
            taunt: true,
            ..Input::default()
        });
        accepted.receive(&[(INPUT_DELAY, taunt)]).unwrap();
        assert!(accepted.confirmed_game().unwrap().fighters[1 - role].taunt > 0);
        let mut count = 0;
        for _ in 0..20 {
            accepted.receive(&[(INPUT_DELAY, taunt)]).unwrap();
            count += accepted
                .advance(Input::default())
                .unwrap()
                .events
                .iter()
                .filter(|event| matches!(event, Event::Taunt { player } if *player == 1 - role))
                .count();
        }
        assert_eq!(count, 1);
        assert_eq!(accepted.rollbacks(), 1);

        let mut rejected = ready(role, 60.0);
        for frame in 0..INPUT_DELAY + MAX_PREDICTION {
            let input = Input {
                taunt: frame == 7,
                ..Input::default()
            };
            assert!(rejected.advance(input).unwrap().events.is_empty());
        }
        assert!(
            rejected.game.fighters[role].taunt > 0,
            "fixture must predict the local taunt"
        );
        assert_eq!(rejected.confirmed_game().unwrap().fighters[role].taunt, 0);
        rejected
            .receive(
                &(INPUT_DELAY..rejected.game.tick)
                    .map(|frame| {
                        (
                            frame,
                            if frame == INPUT_DELAY {
                                pack_input(light())
                            } else {
                                0
                            },
                        )
                    })
                    .collect::<Vec<_>>(),
            )
            .unwrap();
        assert_eq!(rejected.confirmed_game().unwrap().fighters[role].taunt, 0);
        assert!(rejected.confirmed_game().unwrap().fighters[role].stun > 0);
        assert!(!rejected
            .advance(Input::default())
            .unwrap()
            .events
            .iter()
            .any(|event| matches!(event, Event::Taunt { .. })));
    }
}
