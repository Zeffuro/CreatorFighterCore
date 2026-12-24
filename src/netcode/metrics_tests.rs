use super::*;
use crate::{AttackId, ComboScaling, Phase, MAX_HP};

fn peers(local: usize, facing: f32) -> [Rollback; 2] {
    let mut peers = [Rollback::new(local).unwrap(), Rollback::new(local).unwrap()];
    for peer in &mut peers {
        peer.game.phase = Phase::Fighting;
        peer.game.fighters[1 - local].x = if facing > 0.0 { 300.0 } else { 700.0 };
        peer.game.fighters[1 - local].facing = facing;
        peer.game.fighters[local].x = peer.game.fighters[1 - local].x + 70.0 * facing;
        peer.game.fighters[local].facing = -facing;
    }
    assert!(peers.iter().all(|p| p.round_metrics().is_none()));
    peers[0].enable_round_metrics();
    peers
}

fn assert_equal(peers: &[Rollback; 2]) {
    assert_eq!(
        Snapshot::capture(peers[0].game()),
        Snapshot::capture(peers[1].game())
    );
    assert_eq!(peers[0].confirmed_checksum(), peers[1].confirmed_checksum());
    assert_eq!(peers[0].rollbacks(), peers[1].rollbacks());
}

#[test]
fn observer_counts_only_corrected_confirmations_once_and_never_changes_checksums() {
    for local in 0..2 {
        for facing in [-1.0, 1.0] {
            let mut peers = peers(local, facing);
            for _ in 0..MAX_PREDICTION + INPUT_DELAY {
                for peer in &mut peers {
                    assert!(peer.advance(Input::default()).unwrap().advanced);
                }
                assert_equal(&peers);
            }
            let metrics = peers[0].round_metrics().unwrap().current.as_ref().unwrap();
            assert_eq!(metrics.fighting_ticks, INPUT_DELAY);
            assert_eq!(metrics.players[1 - local].attacks_started, 0);
            let packet = (INPUT_DELAY..MAX_PREDICTION + INPUT_DELAY)
                .rev()
                .map(|tick| {
                    (
                        tick,
                        if tick == INPUT_DELAY {
                            pack_input(Input {
                                light: true,
                                ..Input::default()
                            })
                        } else {
                            0
                        },
                    )
                })
                .collect::<Vec<_>>();
            for peer in &mut peers {
                peer.receive(&packet).unwrap();
            }
            assert_equal(&peers);
            assert_eq!(peers[0].rollbacks(), 1);
            assert_eq!(peers[0].game().fighters[local].hp, MAX_HP - 45);
            let metrics = peers[0].round_metrics().unwrap().current.as_ref().unwrap();
            assert_eq!(metrics.fighting_ticks, MAX_PREDICTION + INPUT_DELAY);
            assert_eq!(metrics.players[1 - local].attacks_started, 1);
            assert_eq!(metrics.players[1 - local].damage_dealt, 45);
            let frozen_metrics = serde_json::to_value(peers[0].round_metrics().unwrap()).unwrap();
            let confirmed_checksum = peers[0].confirmed_checksum();
            let mut confirmed_events = Vec::new();
            for _ in 0..MAX_PREDICTION + 4 {
                for (index, peer) in peers.iter_mut().enumerate() {
                    peer.receive(&packet).unwrap();
                    let result = peer.advance(Input::default()).unwrap();
                    if index == 0 {
                        confirmed_events.extend(result.events);
                    }
                }
                assert_equal(&peers);
                assert_eq!(peers[0].confirmed_checksum(), confirmed_checksum);
                assert_eq!(
                    serde_json::to_value(peers[0].round_metrics().unwrap()).unwrap(),
                    frozen_metrics
                );
            }
            assert!(peers[0].stalls() > 0);
            assert_eq!(confirmed_events.iter().filter(|e|matches!(e,Event::AttackStarted{player,id:AttackId::StandPunch}if *player==1-local)).count(),1);
            assert_eq!(
                confirmed_events
                    .iter()
                    .filter(|e| matches!(e,Event::Hit{attacker,damage:45,..}if *attacker==1-local))
                    .count(),
                1
            );
            let resumed = MAX_PREDICTION + INPUT_DELAY;
            for peer in &mut peers {
                peer.receive(&[(resumed, 0)]).unwrap();
            }
            assert_equal(&peers);
            assert_eq!(
                peers[0]
                    .round_metrics()
                    .unwrap()
                    .current
                    .as_ref()
                    .unwrap()
                    .fighting_ticks,
                resumed + 1
            );
        }
    }
}

#[test]
fn optional_metrics_are_per_peer_session_and_candidate_does_not_leak_into_new_online_matches() {
    let mut old = Rollback::new(0).unwrap();
    old.enable_round_metrics();
    old.game.combo_scaling = ComboScaling::ExtendedRounds;
    old.game.phase = Phase::Fighting;
    old.advance(Input::default()).unwrap();
    assert!(old.round_metrics().unwrap().current.is_some());
    let fresh = Rollback::with_rules(0, MatchRules::default()).unwrap();
    assert!(fresh.round_metrics().is_none());
    assert_eq!(fresh.game().combo_scaling, ComboScaling::Baseline);
}
