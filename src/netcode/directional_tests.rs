use super::*;
use crate::{AttackId, AttackStance, MoveFamily, Phase, MAX_HP};

const NORMALS: [AttackId; 8] = [
    AttackId::StandPunch,
    AttackId::LowPunch,
    AttackId::ForwardPunch,
    AttackId::AirPunch,
    AttackId::StandKick,
    AttackId::LowKick,
    AttackId::ForwardKick,
    AttackId::AirKick,
];

fn command(id: AttackId, facing: f32) -> Input {
    Input {
        light: id.family() == MoveFamily::Punch,
        kick: id.family() == MoveFamily::Kick,
        down: id.spec().stance == AttackStance::Low,
        left: matches!(id, AttackId::ForwardPunch | AttackId::ForwardKick) && facing < 0.0,
        right: matches!(id, AttackId::ForwardPunch | AttackId::ForwardKick) && facing > 0.0,
        ..Input::default()
    }
}

#[test]
fn late_directional_edges_restore_exact_identity_and_confirm_start_once() {
    for local in 0..2 {
        for facing in [-1.0, 1.0] {
            for id in NORMALS {
                let remote = 1 - local;
                let mut peer = Rollback::new(local).unwrap();
                peer.game.phase = Phase::Fighting;
                peer.game.fighters[remote].x = if facing > 0.0 { 300.0 } else { 700.0 };
                peer.game.fighters[remote].facing = facing;
                peer.game.fighters[local].x = peer.game.fighters[remote].x + 250.0 * facing;
                peer.game.fighters[local].facing = -facing;
                if id.spec().stance == AttackStance::Air {
                    peer.game.fighters[remote].y = 50.0;
                }
                peer.game.hitstop = 4;
                let mut expected = peer.game.clone();
                let edge = command(id, facing);
                let packet = (INPUT_DELAY..=7)
                    .map(|tick| {
                        (
                            tick,
                            if tick == INPUT_DELAY {
                                pack_input(edge)
                            } else {
                                0
                            },
                        )
                    })
                    .collect::<Vec<_>>();
                for tick in 0..8 {
                    let result = peer.advance(Input::default()).unwrap();
                    assert!(result.advanced);
                    assert!(result.events.is_empty());
                    let mut inputs = [Input::default(); 2];
                    if tick == INPUT_DELAY {
                        inputs[remote] = edge;
                    }
                    expected.step(inputs);
                }
                assert!(peer.game.fighters[remote].attack.is_none());
                // Out-of-order redundancy must correct the original command, never resample current direction.
                let mut reversed = packet.clone();
                reversed.reverse();
                peer.receive(&reversed).unwrap();
                assert_eq!(peer.rollbacks(), 1);
                assert_eq!(Snapshot::capture(peer.game()), Snapshot::capture(&expected));
                assert_eq!(peer.game.fighters[remote].attack.unwrap().id, id);
                let checksum = peer.confirmed_checksum().unwrap();
                peer.receive(&packet).unwrap();
                assert_eq!(peer.confirmed_checksum(), Some(checksum));
                let mut events = Vec::new();
                for _ in 0..3 {
                    peer.receive(&reversed).unwrap();
                    events.extend(peer.advance(Input::default()).unwrap().events);
                }
                assert_eq!(events.iter().filter(|e|matches!(e,Event::AttackStarted{player,id:actual}if *player==remote&&*actual==id)).count(),1);
                assert_eq!(
                    events
                        .iter()
                        .filter(|e| matches!(e, Event::Swing(_)))
                        .count(),
                    1
                );
            }
        }
    }
}

#[test]
fn late_last_air_edges_restore_landing_recovery_without_confirmed_grounded_overheads() {
    for local in 0..2 {
        for facing in [-1.0, 1.0] {
            for id in [AttackId::AirPunch, AttackId::AirKick, AttackId::AirHeavy] {
                let remote = 1 - local;
                let mut peer = Rollback::new(local).unwrap();
                peer.game.phase = Phase::Fighting;
                peer.game.fighters[remote].x = if facing > 0.0 { 300.0 } else { 700.0 };
                peer.game.fighters[remote].facing = facing;
                peer.game.fighters[local].x = peer.game.fighters[remote].x + 70.0 * facing;
                peer.game.fighters[local].facing = -facing;
                peer.game.fighters[remote].y = 3.1;
                peer.game.fighters[remote].vy = -1.0;
                let mut expected = peer.game.clone();
                let edge = Input {
                    light: id == AttackId::AirPunch,
                    kick: id == AttackId::AirKick,
                    heavy: id == AttackId::AirHeavy,
                    ..Input::default()
                };
                for tick in 0..8 {
                    assert!(peer.advance(Input::default()).unwrap().advanced);
                    let mut inputs = [Input::default(); 2];
                    if tick == INPUT_DELAY {
                        inputs[remote] = edge;
                    }
                    expected.step(inputs);
                }
                let packet = (INPUT_DELAY..8)
                    .rev()
                    .map(|tick| {
                        (
                            tick,
                            if tick == INPUT_DELAY {
                                pack_input(edge)
                            } else {
                                0
                            },
                        )
                    })
                    .collect::<Vec<_>>();
                peer.receive(&packet).unwrap();
                assert_eq!(peer.rollbacks(), 1);
                assert_eq!(Snapshot::capture(peer.game()), Snapshot::capture(&expected));
                let attack = peer.game().fighters[remote].attack.unwrap();
                assert_eq!(attack.id, id);
                assert_eq!(
                    attack.spec().phase(attack.tick),
                    crate::AttackPhase::Recovery
                );
                assert_eq!(peer.game().fighters[local].hp, MAX_HP);
                let events = peer.advance(Input::default()).unwrap().events;
                assert_eq!(events.iter().filter(|e|matches!(e,Event::AttackStarted{player,id:actual}if *player==remote&&*actual==id)).count(),1);
                assert!(!events.iter().any(|e| matches!(e, Event::Hit { .. })));
            }
        }
    }
}
