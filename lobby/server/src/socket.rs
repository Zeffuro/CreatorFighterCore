use crate::{Lobby, rooms::Membership};
use axum::extract::ws::{Message, WebSocket};
use creator_fighter_protocol::{ClientMessage, ErrorCode, ServerMessage};
use std::time::{Duration, Instant};
use tokio::{
    sync::{OwnedSemaphorePermit, mpsc},
    time::{sleep_until, timeout},
};

const SEND_BUDGET: Duration = Duration::from_secs(2);

struct Lease {
    lobby: Lobby,
    id: u64,
    member: Membership,
}
impl Drop for Lease {
    fn drop(&mut self) {
        self.lobby
            .0
            .rooms
            .lock()
            .unwrap()
            .remove(&self.member.code, self.id);
    }
}

async fn send(socket: &mut WebSocket, event: &ServerMessage) -> bool {
    let Ok(json) = serde_json::to_string(event) else {
        return false;
    };
    matches!(
        timeout(SEND_BUDGET, socket.send(Message::Text(json.into()))).await,
        Ok(Ok(()))
    )
}

fn decode(message: Message) -> Result<ClientMessage, ErrorCode> {
    let Message::Text(text) = message else {
        return Err(ErrorCode::Invalid);
    };
    serde_json::from_str(&text).map_err(|_| ErrorCode::Invalid)
}

pub async fn run(
    lobby: Lobby,
    id: u64,
    mut socket: WebSocket,
    _permit: OwnedSemaphorePermit,
    gate: Option<crate::listener::ConnectionGate>,
) {
    let first = match timeout(Duration::from_secs(5), socket.recv()).await {
        Ok(Some(Ok(frame))) => decode(frame),
        _ => return,
    };
    let (tx, mut rx) = mpsc::channel(8);
    let entered = first.and_then(|request| {
        lobby
            .0
            .rooms
            .lock()
            .unwrap()
            .enter(&lobby.0.config, id, tx, request)
    });
    let (member, welcome) = match entered {
        Ok(entered) => entered,
        Err(code) => {
            let _ = send(&mut socket, &ServerMessage::Error { code }).await;
            return;
        }
    };
    let lease = Lease { lobby, id, member };
    if let Some(gate) = gate {
        gate.admit();
    }
    if !send(&mut socket, &welcome).await {
        return;
    }
    let mut deadline = tokio::time::Instant::from_std(lease.member.deadline);
    let mut rate = (Instant::now(), 0usize);
    loop {
        tokio::select! {
            _ = sleep_until(deadline) => {
                lease.lobby.0.rooms.lock().unwrap().expire(&lease.lobby.0.config);
                let _ = send(&mut socket, &ServerMessage::Error { code: ErrorCode::Expired }).await;
                break;
            }
            event = rx.recv() => {
                let Some(event) = event else { break; };
                let terminal = matches!(event, ServerMessage::Complete | ServerMessage::PeerLeft | ServerMessage::Error {..});
                if !send(&mut socket, &event).await || terminal { break; }
            }
            message = socket.recv() => {
                let Some(Ok(message)) = message else { break; };
                if matches!(message, Message::Close(_)) { break; }
                if rate.0.elapsed() >= Duration::from_secs(1) { rate = (Instant::now(), 0); }
                rate.1 += 1;
                if matches!(message, Message::Ping(_) | Message::Pong(_)) && rate.1 <= 20 {
                    if let Message::Ping(payload) = message
                        && !matches!(timeout(SEND_BUDGET, socket.send(Message::Pong(payload))).await, Ok(Ok(()))) {
                        break;
                    }
                    continue;
                }
                let request = if rate.1 > 20 { Err(ErrorCode::RateLimited) } else { decode(message) };
                if matches!(request, Ok(ClientMessage::Extend {})) {
                    let extended = lease.lobby.0.rooms.lock().unwrap()
                        .extend(&lease.lobby.0.config, &lease.member, id);
                    if let Some(next) = extended {
                        deadline = tokio::time::Instant::from_std(next);
                        let remaining = next.saturating_duration_since(Instant::now());
                        let remaining_secs = (remaining.as_secs() + u64::from(remaining.subsec_nanos() != 0)) as u16;
                        if !send(&mut socket, &ServerMessage::Extended { remaining_secs }).await { break; }
                    }
                    continue;
                }
                let outcome = request.and_then(|request| {
                    lease.lobby.0.rooms.lock().unwrap().signal(&lease.member, id, request)
                });
                if let Err(code) = outcome {
                    let _ = send(&mut socket, &ServerMessage::Error { code }).await; break;
                }
            }
        }
    }
    let _ = timeout(SEND_BUDGET, socket.send(Message::Close(None))).await;
}
