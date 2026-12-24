#![forbid(unsafe_code)]

pub use creator_fighter_protocol as protocol;

pub use protocol::{
    CHANNEL_PROTOCOL, CONTROL_CHANNEL_ID, CONTROL_LABEL, INPUT_CHANNEL_ID, INPUT_LABEL,
};

#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
mod native;
#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
pub use native::{ConnectionPath, DataConnection, LobbyConnection, Packet, PacketKind};
