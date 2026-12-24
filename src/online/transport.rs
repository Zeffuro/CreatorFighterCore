use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(super) enum TransportEvent {
    Room {
        room: String,
        player: usize,
        remaining_secs: u16,
    },
    Connected,
    Extended {
        remaining_secs: u16,
    },
    Packet {
        control: bool,
        data: String,
    },
    Error {
        message: String,
    },
}

#[cfg(not(target_arch = "wasm32"))]
#[path = "native.rs"]
mod platform;
#[cfg(target_arch = "wasm32")]
#[path = "browser.rs"]
mod platform;
pub(super) use platform::Transport;
