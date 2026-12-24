use super::*;
use crate::{Move, Phase};

#[test]
fn corrected_terminal_hits_emit_one_confirmed_knockout_and_rejected_ko_emits_none() {
    for guarded in [false, true] {
        let mut peer = ready();
        peer.game.rules.wins_required = 1;
        peer.game.fighters[1].hp = Move::Kick.damage();
        let mut baseline = peer.game.clone();
        let attack = Input {
            kick: true,
            ..Input::default()
        };
        let remote = Input {
            guard: guarded,
            kick: !guarded,
            ..Input::default()
        };
        let contact = INPUT_DELAY + u64::from(Move::Kick.startup());
        for tick in 0..=contact {
            assert!(peer
                .advance(if tick == 0 { attack } else { Input::default() })
                .unwrap()
                .events
                .is_empty());
            baseline.step([
                if tick == INPUT_DELAY {
                    attack
                } else {
                    Input::default()
                },
                if tick == if guarded { contact } else { INPUT_DELAY } {
                    remote
                } else {
                    Input::default()
                },
            ]);
        }
        assert!(
            peer.game.ko_slowdown > 0,
            "unconfirmed prediction should reach KO"
        );
        let authoritative = (INPUT_DELAY..=contact)
            .map(|tick| {
                (
                    tick,
                    if tick == if guarded { contact } else { INPUT_DELAY } {
                        pack_input(remote)
                    } else {
                        0
                    },
                )
            })
            .collect::<Vec<_>>();
        peer.receive(&authoritative).unwrap();
        assert_eq!(peer.rollbacks(), 1);
        assert_eq!(Snapshot::capture(peer.game()), Snapshot::capture(&baseline));
        peer.receive(&[(contact + 1, 0)]).unwrap();
        let mut events = Vec::new();
        for _ in 0..20 {
            peer.receive(&authoritative).unwrap();
            let result = peer.advance(Input::default()).unwrap();
            if result.advanced {
                baseline.step([Input::default(); 2]);
            }
            events.extend(result.events);
            assert_eq!(Snapshot::capture(peer.game()), Snapshot::capture(&baseline));
        }
        assert!(peer.stalls() > 0);
        assert_eq!(
            events
                .iter()
                .filter(|event| matches!(event, Event::Knockout { match_end: true }))
                .count(),
            usize::from(!guarded)
        );
        assert_eq!(
            events
                .iter()
                .filter(|event| matches!(event, Event::RoundOver))
                .count(),
            usize::from(!guarded)
        );
        peer.receive(
            &(contact + 1..contact + 20)
                .map(|tick| (tick, 0))
                .collect::<Vec<_>>(),
        )
        .unwrap();
        while peer.game.tick < 180 {
            peer.receive(&[(peer.game.tick + INPUT_DELAY, 0)]).unwrap();
            let result = peer.advance(Input::default()).unwrap();
            assert!(result.advanced);
            assert!(!result
                .events
                .iter()
                .any(|event| matches!(event, Event::Knockout { .. } | Event::RoundOver)));
            baseline.step([Input::default(); 2]);
            assert_eq!(Snapshot::capture(peer.game()), Snapshot::capture(&baseline));
        }
        assert_eq!(peer.game.ko_slowdown, 0);
        assert_eq!(
            peer.game.phase,
            if guarded {
                Phase::Fighting
            } else {
                Phase::MatchEnd { winner: 0 }
            }
        );
    }
}

fn ready() -> Rollback {
    let mut peer = Rollback::new(0).unwrap();
    peer.game.phase = Phase::Fighting;
    peer.game.fighters[0].x = 300.0;
    peer.game.fighters[1].x = 350.0;
    peer
}

#[test]
fn nondefault_rules_survive_prediction_correction_and_checksum() {
    let rules = MatchRules {
        round_seconds: 30,
        wins_required: 3,
    };
    let mut peer = Rollback::with_rules(0, rules).unwrap();
    peer.game.phase = Phase::Fighting;
    peer.game.fighters[0].x = 300.0;
    peer.game.fighters[1].x = 350.0;
    let mut baseline = peer.game.clone();
    let light = Input {
        light: true,
        ..Input::default()
    };
    for input in [light, Input::default(), Input::default()] {
        assert!(peer.advance(input).unwrap().advanced);
    }
    let guard = Input {
        guard: true,
        ..Input::default()
    };
    peer.receive(&[(2, pack_input(guard))]).unwrap();
    for tick in 0..3 {
        baseline.step([
            if tick == INPUT_DELAY {
                light
            } else {
                Input::default()
            },
            if tick == INPUT_DELAY {
                guard
            } else {
                Input::default()
            },
        ]);
    }
    assert_eq!(peer.rollbacks(), 1);
    assert_eq!(peer.game.rules, rules);
    assert_eq!(Snapshot::capture(peer.game()), Snapshot::capture(&baseline));
    assert_eq!(
        peer.confirmed_checksum(),
        Some((2, checksum(&Snapshot::capture(&baseline))))
    );
    let mut different = baseline.clone();
    different.rules.wins_required = 1;
    assert_ne!(
        checksum(&Snapshot::capture(&different)),
        checksum(&Snapshot::capture(&baseline))
    );
    assert!(Rollback::with_rules(
        0,
        MatchRules {
            round_seconds: 10,
            ..rules
        }
    )
    .is_err());
    assert!(Rollback::with_rules(
        0,
        MatchRules {
            wins_required: 0,
            ..rules
        }
    )
    .is_err());
    assert!(Rollback::with_rules(2, rules).is_err());
}

#[test]
fn stalls_bound_prediction_and_preserve_unscheduled_edges() {
    let mut peer = Rollback::new(0).unwrap();
    assert_eq!(peer.pending_packet(), vec![(0, 0), (1, 0)]);
    for _ in 0..INPUT_DELAY + MAX_PREDICTION {
        assert!(peer.advance(Input::default()).unwrap().advanced);
    }
    assert_eq!(peer.game().tick, 10);
    assert_eq!(peer.confirmed_tick(), Some(1));
    let packet = peer.pending_packet();
    let edge = Input {
        light: true,
        ..Input::default()
    };
    for _ in 0..5 {
        assert!(!peer.advance(edge).unwrap().advanced);
    }
    assert_eq!(peer.pending_packet(), packet);
    assert_eq!(peer.stalls(), 5);
    peer.receive(&(2..12).map(|tick| (tick, 0)).collect::<Vec<_>>())
        .unwrap();
    assert!(peer.advance(edge).unwrap().advanced);
    assert_eq!(peer.local[&12], pack_input(edge));
}

#[test]
fn corrected_guard_replaces_speculative_hit_and_effects_emit_once() {
    let mut peer = ready();
    let contact = INPUT_DELAY + u64::from(Move::Kick.startup());
    for tick in 0..=contact {
        let input = Input {
            kick: tick == 0,
            ..Input::default()
        };
        assert!(peer.advance(input).unwrap().events.is_empty());
    }
    assert!(peer.game.fighters[1].hp < crate::MAX_HP);
    assert!(peer.game.events.is_empty());
    let guard = pack_input(Input {
        guard: true,
        ..Input::default()
    });
    let authoritative = (INPUT_DELAY..=contact)
        .map(|tick| (tick, if tick == contact { guard } else { 0 }))
        .collect::<Vec<_>>();
    peer.receive(&authoritative).unwrap();
    assert_eq!(peer.rollbacks(), 1);
    let corrected = peer.advance(Input::default()).unwrap().events;
    assert!(corrected.contains(&Event::Swing(Move::Kick)));
    assert!(corrected
        .iter()
        .any(|event| matches!(event, Event::Hit { blocked: true, .. })));
    assert!(!corrected
        .iter()
        .any(|event| matches!(event, Event::Hit { blocked: false, .. })));
    assert!(peer.game.fighters[1].input.guard);
    assert!(!peer.game.fighters[1].input.light);
    peer.receive(&authoritative).unwrap();
    for _ in 0..20 {
        assert!(peer.advance(Input::default()).unwrap().events.is_empty());
    }
    assert_eq!(peer.rollbacks(), 1);
}

#[test]
fn remote_prediction_holds_guard_and_movement_but_clears_action_edges() {
    let mut peer = ready();
    let input = Input {
        left: true,
        guard: true,
        heavy: true,
        throw: true,
        jump: true,
        ..Input::default()
    };
    peer.receive(&[(2, pack_input(input))]).unwrap();
    for _ in 0..4 {
        peer.advance(Input::default()).unwrap();
    }
    let predicted = peer.game.fighters[1].input;
    assert!(predicted.left && predicted.guard);
    assert!(!predicted.heavy && !predicted.jump && !predicted.throw);
    assert_eq!(pack_input(predicted), pack_input(predicted_input(input)));
}

#[test]
fn malformed_or_conflicting_packets_are_transactionally_rejected() {
    assert!(Rollback::new(2).is_err());
    let mut peer = Rollback::new(0).unwrap();
    for packet in [
        vec![(2, 1 << 12)],
        vec![(2, 1), (121, 0)],
        vec![(2, 0), (2, 1)],
        vec![(0, 1)],
        vec![(2, 0); 33],
    ] {
        assert!(peer.receive(&packet).is_err());
        assert_eq!(peer.remote.len(), 2);
        assert_eq!(peer.remote_frontier, 2);
        assert_eq!(peer.game.tick, 0);
    }
    peer.receive(&[(3, 4), (2, 0), (3, 4)]).unwrap();
    assert_eq!(peer.remote_frontier, 4);
    assert!(peer.receive(&[(3, 0)]).unwrap_err().contains("rewritten"));
}

#[test]
fn confirmed_history_is_bounded_and_ancient_rewrites_are_rejected() {
    let mut peer = Rollback::new(0).unwrap();
    for tick in 0..600 {
        peer.receive(&[(tick + INPUT_DELAY, 0)]).unwrap();
        assert!(peer.advance(Input::default()).unwrap().advanced);
    }
    assert_eq!(peer.confirmed_tick(), Some(599));
    assert_eq!(peer.frames.len(), HISTORY_FRAMES as usize);
    assert!(peer.local.len() <= HISTORY_FRAMES as usize + INPUT_DELAY as usize);
    assert!(peer.remote.len() <= HISTORY_FRAMES as usize + INPUT_DELAY as usize);
    assert_eq!(peer.checksums.len(), HISTORY_FRAMES as usize);
    assert_eq!(peer.checksum_at(0), None);
    assert_eq!(peer.confirmed_checksum().unwrap().0, 599);
    assert!(peer.receive(&[(0, 0)]).unwrap_err().contains("older"));
    assert_eq!(peer.pending_packet().len(), REDUNDANCY_FRAMES);
}

fn scripted(player: usize, tick: u64) -> Input {
    Input {
        right: player == 0 && (90..125).contains(&tick),
        left: player == 1 && (90..125).contains(&tick),
        guard: player == 1 && (130..146).contains(&tick),
        light: player == 0 && [130, 180, 240, 390].contains(&tick),
        heavy: player == 1 && [165, 275, 430].contains(&tick),
        special: player == 0 && [210, 330].contains(&tick),
        kick: player == 1 && [190, 360].contains(&tick),
        jump: tick == 300,
        ..Input::default()
    }
}

#[test]
fn loss_jitter_reordering_and_redundancy_match_the_authoritative_baseline() {
    let mut peers = [Rollback::new(0).unwrap(), Rollback::new(1).unwrap()];
    let mut packets = Vec::<(u64, usize, Vec<(u64, u16)>)>::new();
    let mut recorded = [BTreeMap::new(), BTreeMap::new()];
    let mut emitted = [Vec::new(), Vec::new()];
    let target = 600;
    let mut complete = false;
    let mut largest_repair_window = 0;
    for wall in 0..2000u64 {
        let mut due = Vec::new();
        packets.retain(|(at, player, packet)| {
            if *at <= wall {
                due.push((*player, packet.clone()));
                false
            } else {
                true
            }
        });
        for (player, packet) in due.into_iter().rev() {
            peers[player].receive(&packet).unwrap();
        }
        for player in 0..2 {
            let peer = &mut peers[player];
            if peer.game.tick < target {
                let advance = peer.advance(scripted(player, peer.game.tick)).unwrap();
                emitted[player].extend(advance.events);
            }
            let packet = peer.pending_packet();
            recorded[player].extend(packet.iter().copied());
            let needed = peers[1 - player].remote_frontier;
            if let Some(&(latest, _)) = packet.last() {
                if needed <= latest {
                    let repair_window = latest - needed + 1;
                    largest_repair_window = largest_repair_window.max(repair_window);
                    assert!(repair_window <= REDUNDANCY_FRAMES as u64);
                    assert!(packet[0].0 <= needed);
                }
            }
            let outage = (80..112).contains(&wall) || (player == 0 && (350..375).contains(&wall));
            if !outage && !(wall + player as u64 * 3).is_multiple_of(7) {
                let delay = (wall * 17 + player as u64 * 11) % 14;
                packets.push((wall + delay, 1 - player, packet));
            }
        }
        if peers
            .iter()
            .all(|peer| peer.game.tick == target && peer.confirmed_tick() == Some(target - 1))
        {
            complete = true;
            break;
        }
    }
    assert!(
        complete,
        "redundant delivery must recover packet loss without deadlock: {:?}",
        peers
            .iter()
            .map(|peer| (
                peer.game.tick,
                peer.remote_frontier,
                peer.next_confirm,
                peer.pending_packet().first().copied(),
                peer.pending_packet().last().copied()
            ))
            .collect::<Vec<_>>()
    );
    let mut baseline = Match::new();
    let mut expected_effects = Vec::new();
    for tick in 0..target {
        baseline.step([
            unpack_input(recorded[0][&tick]).unwrap(),
            unpack_input(recorded[1][&tick]).unwrap(),
        ]);
        expected_effects.append(&mut baseline.events);
    }
    assert!(!expected_effects.is_empty());
    assert!(
        largest_repair_window > 16,
        "fixture must exercise the former deadlock window"
    );
    for (player, peer) in peers.iter_mut().enumerate() {
        emitted[player].append(&mut peer.effects);
        assert_eq!(Snapshot::capture(peer.game()), Snapshot::capture(&baseline));
        assert_eq!(emitted[player], expected_effects);
        assert_eq!(
            peer.confirmed_checksum().unwrap().1,
            checksum(&Snapshot::capture(&baseline))
        );
        assert!(peer.rollbacks() > 0);
    }
    assert!(peers.iter().map(Rollback::stalls).sum::<u64>() > 0);
    assert_eq!(peers[0].confirmed_checksum(), peers[1].confirmed_checksum());
}

#[test]
fn late_throw_tech_restores_predicted_lift_and_confirmed_events_emit_once() {
    for attacker in 0..2 {
        for direction in [-1.0, 1.0] {
            let mut peer = Rollback::new(attacker).unwrap();
            peer.game.phase = Phase::Fighting;
            peer.game.fighters[attacker].x = 500.0;
            peer.game.fighters[1 - attacker].x = 500.0 + 50.0 * direction;
            let mut baseline = peer.game.clone();
            let capture = INPUT_DELAY + u64::from(Move::Throw.startup());
            let tech_tick = capture + 7;
            peer.receive(&(INPUT_DELAY..tech_tick).map(|t| (t, 0)).collect::<Vec<_>>())
                .unwrap();
            let mut events = Vec::new();
            let throw = Input {
                throw: true,
                ..Input::default()
            };
            for tick in 0..capture + 11 {
                let advance = peer
                    .advance(if tick == 0 { throw } else { Input::default() })
                    .unwrap();
                assert!(advance.advanced);
                events.extend(advance.events);
                let mut inputs = [Input::default(); 2];
                if tick == INPUT_DELAY {
                    inputs[attacker] = throw;
                }
                if tick == tech_tick {
                    inputs[1 - attacker] = Input {
                        guard: true,
                        ..throw
                    };
                }
                baseline.step(inputs);
            }
            assert_eq!(peer.game.fighters[1 - attacker].hp, crate::MAX_HP);
            assert!(peer.game.grapple.is_some());
            assert!(peer.game.fighters[1 - attacker].y > 0.0);
            let packet = (tech_tick..capture + 20)
                .map(|t| {
                    (
                        t,
                        if t == tech_tick {
                            pack_input(Input {
                                guard: true,
                                ..throw
                            })
                        } else {
                            0
                        },
                    )
                })
                .collect::<Vec<_>>();
            peer.receive(&packet).unwrap();
            assert_eq!(peer.rollbacks(), 1);
            assert_eq!(Snapshot::capture(&peer.game), Snapshot::capture(&baseline));
            for _ in 0..3 {
                peer.receive(&packet).unwrap();
                events.extend(peer.advance(Input::default()).unwrap().events);
            }
            assert_eq!(
                events
                    .iter()
                    .filter(|e| matches!(e, Event::ThrowCapture { .. }))
                    .count(),
                1
            );
            assert_eq!(
                events
                    .iter()
                    .filter(|e| matches!(e, Event::ThrowTech { .. }))
                    .count(),
                1
            );
            assert_eq!(
                events
                    .iter()
                    .filter(|e| matches!(e, Event::ThrowRelease { .. }))
                    .count(),
                0
            );
        }
    }
}
