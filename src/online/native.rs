use super::TransportEvent;
use creator_fighter_connect::{
    protocol::{ClientMessage, Role, ServerMessage, SessionIdentity, SessionMode, VERSION},
    LobbyConnection, PacketKind,
};
use std::{sync::Arc, time::Duration};
use tokio::sync::{watch, Notify};

#[path = "inbox.rs"]
mod inbox;
use inbox::Inbox;

pub struct Transport {
    outgoing: Inbox<(bool, String)>,
    incoming: Inbox<TransportEvent>,
    commands: Arc<Notify>,
    stop: watch::Sender<bool>,
    extensions: watch::Sender<u64>,
}

impl Transport {
    pub fn start(room: &str) -> Self {
        let outgoing = Inbox::new(32);
        let commands = Arc::new(Notify::new());
        let events = Inbox::new(64);
        let incoming = events.clone();
        let pending = outgoing.clone();
        let wake = commands.clone();
        let (stop, stopped) = watch::channel(false);
        let (extensions, extension_requests) = watch::channel(0);
        let room = room.to_owned();
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build();
            let result = match runtime {
                Ok(runtime) => runtime.block_on(run(
                    room,
                    pending,
                    wake,
                    events.clone(),
                    stopped,
                    extension_requests,
                )),
                Err(error) => Err(error.to_string()),
            };
            if let Err(message) = result {
                events.fail(TransportEvent::Error { message });
            }
        });
        Self {
            outgoing,
            incoming,
            commands,
            stop,
            extensions,
        }
    }

    pub fn poll(&self) -> Vec<TransportEvent> {
        self.incoming.drain()
    }

    pub fn extend(&self) {
        self.extensions
            .send_modify(|revision| *revision = revision.wrapping_add(1));
    }

    pub fn send(&self, control: bool, data: &str) -> Result<(), String> {
        if control {
            self.outgoing.reliable((true, data.into()))?;
        } else {
            self.outgoing.input((false, data.into()));
        }
        self.commands.notify_one();
        Ok(())
    }
}

impl Drop for Transport {
    fn drop(&mut self) {
        let _ = self.stop.send(true);
    }
}

async fn run(
    room: String,
    commands: Inbox<(bool, String)>,
    wake: Arc<Notify>,
    events: Inbox<TransportEvent>,
    mut stopped: watch::Receiver<bool>,
    extensions: watch::Receiver<u64>,
) -> Result<(), String> {
    let identity = SessionIdentity {
        core: "creator-fighter".into(),
        content_hash: env!("CF_BUILD_HASH").into(),
        compatibility_hash: env!("CF_RULES_HASH").into(),
        mode: SessionMode::SharedConsole,
    };
    let auth = if room.is_empty() {
        ClientMessage::Create {
            version: VERSION,
            access_token: String::new(),
            identity,
        }
    } else {
        ClientMessage::Join {
            version: VERSION,
            access_token: String::new(),
            room,
            identity,
        }
    };
    let url = std::env::var("CREATOR_FIGHTER_LOBBY_URL")
        .unwrap_or_else(|_| "ws://127.0.0.1:8080/lobby".into());
    let connect = async {
        let lobby = LobbyConnection::open(&url, &auth)
            .await
            .map_err(|e| e.to_string())?;
        let (player, remaining_secs) = match &lobby.welcome {
            ServerMessage::Welcome {
                role,
                remaining_secs,
                ..
            } => (usize::from(*role != Role::Host), *remaining_secs),
            _ => return Err("Invalid lobby response".into()),
        };
        events.reliable(TransportEvent::Room {
            room: lobby.room().into(),
            player,
            remaining_secs,
        })?;
        lobby
            .establish_with_extensions(extensions, |remaining_secs| {
                let _ = events.reliable(TransportEvent::Extended { remaining_secs });
            })
            .await
            .map_err(|e| e.to_string())
    };
    let mut peer = tokio::select! {
        result = connect => result?,
        _ = stopped.changed() => return Ok(()),
    };
    events.reliable(TransportEvent::Connected)?;
    loop {
        tokio::select! {
            _ = stopped.changed() => break,
            (control, data) = next_command(&commands, &wake) => {
                let result = if control { peer.send_control(data.as_bytes()).await }
                    else { peer.try_send_input(data.as_bytes()).await };
                result.map_err(|e| e.to_string())?;
            }
            received = peer.receive(Duration::from_secs(15)) => {
                let packet = received.map_err(|e| e.to_string())?;
                let data = String::from_utf8(packet.bytes).map_err(|_| "Invalid peer packet")?;
                let event = TransportEvent::Packet { control: matches!(packet.kind, PacketKind::Control), data };
                if matches!(packet.kind, PacketKind::Control) { events.reliable(event)?; }
                else { events.input(event); }
            }
        }
    }
    let _ = peer.close().await;
    Ok(())
}

async fn next_command(commands: &Inbox<(bool, String)>, wake: &Notify) -> (bool, String) {
    loop {
        let notified = wake.notified();
        if let Some(command) = commands.next() {
            return command;
        }
        notified.await;
    }
}
