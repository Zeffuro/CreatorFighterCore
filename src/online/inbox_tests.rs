use super::*;
use creator_fighter::{
    netcode::Rollback,
    replay::{unpack_input, Snapshot},
    Event, Input, Match,
};
use std::collections::BTreeMap;

#[test]
fn input_flood_preserves_reliable_order_and_one_latest_slot() {
    let inbox = Inbox::new(4);
    for reliable in ["room", "connected", "hello", "ready"] {
        inbox.reliable(reliable.to_owned()).unwrap();
        for input in 0..1001 {
            inbox.input(input.to_string());
            let buffer = inbox.0.lock().unwrap();
            assert!(buffer.reliable.len() <= 4);
            assert!(buffer.latest_input.is_some());
        }
    }
    assert_eq!(
        inbox.drain(),
        ["room", "connected", "hello", "ready", "1000"]
    );
    assert!(inbox.drain().is_empty());
}

#[test]
fn outgoing_input_cannot_fill_or_overtake_control_capacity() {
    let inbox = Inbox::new(2);
    for input in 0..2000 {
        inbox.input(input);
    }
    inbox.reliable(9000).unwrap();
    inbox.reliable(9001).unwrap();
    assert_eq!(inbox.next(), Some(9000));
    assert_eq!(inbox.next(), Some(9001));
    assert_eq!(inbox.next(), Some(1999));
    assert_eq!(inbox.next(), None);
}

#[test]
fn reliable_overflow_preserves_queued_controls_then_reports_terminal_error() {
    let inbox = Inbox::new(2);
    inbox.reliable("hello").unwrap();
    inbox.reliable("ready").unwrap();
    assert!(inbox.reliable("overflow").is_err());
    inbox.input("stale input");
    inbox.fail("terminal error");
    inbox.input("late input");
    assert_eq!(inbox.drain(), ["hello", "ready", "terminal error"]);
    assert!(inbox.reliable("late control").is_err());
    assert!(inbox.drain().is_empty());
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
        ..Input::default()
    }
}

#[test]
fn two_second_consumer_pause_coalesces_real_inputs_then_corrects_without_replayed_effects() {
    let mut peers = [Rollback::new(0).unwrap(), Rollback::new(1).unwrap()];
    let inboxes = [Inbox::new(64), Inbox::new(64)];
    let mut transit = Vec::<(u64, usize, Vec<(u64, u16)>)>::new();
    let mut recorded = [BTreeMap::new(), BTreeMap::new()];
    let mut effects = [Vec::<Event>::new(), Vec::new()];
    let mut paused_deliveries = 0;
    let mut complete = false;
    for wall in 0..2200u64 {
        let paused = (160..280).contains(&wall);
        let mut due = Vec::new();
        transit.retain(|(at, player, frames)| {
            if *at <= wall {
                due.push((*player, frames.clone()));
                false
            } else {
                true
            }
        });
        for (player, frames) in due.into_iter().rev() {
            inboxes[player].input(frames);
            if player == 0 && paused {
                paused_deliveries += 1;
            }
        }
        for player in 0..2 {
            if !(player == 0 && paused) {
                for frames in inboxes[player].drain() {
                    peers[player].receive(&frames).unwrap();
                }
                if peers[player].game().tick < 600 {
                    let result = peers[player]
                        .advance(scripted(player, peers[player].game().tick))
                        .unwrap();
                    effects[player].extend(result.events);
                }
            }
            let frames = peers[player].pending_packet();
            recorded[player].extend(frames.iter().copied());
            if !(wall + player as u64 * 3).is_multiple_of(7) {
                transit.push((
                    wall + (wall * 17 + player as u64 * 11) % 14,
                    1 - player,
                    frames,
                ));
            }
        }
        if peers
            .iter()
            .all(|peer| peer.game().tick == 600 && peer.confirmed_tick() == Some(599))
        {
            complete = true;
            break;
        }
    }
    assert!(
        paused_deliveries > 64,
        "fixture must overflow the former mixed FIFO while consumer is paused"
    );
    assert!(complete);
    let mut baseline = Match::new();
    let mut expected = Vec::new();
    for tick in 0..600 {
        baseline.step([
            unpack_input(recorded[0][&tick]).unwrap(),
            unpack_input(recorded[1][&tick]).unwrap(),
        ]);
        expected.append(&mut baseline.events);
    }
    assert!(!expected.is_empty());
    for (player, peer) in peers.iter().enumerate() {
        assert_eq!(Snapshot::capture(peer.game()), Snapshot::capture(&baseline));
        assert_eq!(effects[player], expected);
    }
    assert!(peers[0].rollbacks() + peers[1].rollbacks() > 0);
    assert!(peers[1].stalls() > 0);
    assert_eq!(peers[0].confirmed_checksum(), peers[1].confirmed_checksum());
}
