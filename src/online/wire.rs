use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Message {
    Hello {
        build: String,
        rules: String,
        input_version: u16,
        player: PlayerOffer,
    },
    Ready {
        epoch: u32,
        revisions: [u32; 2],
        settings: creator_fighter::MatchRules,
        stage: String,
        fighters: [String; 2],
    },
    Inputs {
        epoch: u32,
        frames: Vec<(u64, u16)>,
    },
    Check {
        epoch: u32,
        tick: u64,
        hash: String,
    },
    LobbyRequest {
        epoch: u32,
        frames: Vec<(u64, u16)>,
    },
    LobbyNext {
        epoch: u32,
        frames: Vec<(u64, u16)>,
    },
    Offer {
        epoch: u32,
        revision: u32,
        player: PlayerOffer,
    },
    Ping {
        id: u32,
    },
    Pong {
        id: u32,
    },
}

impl Message {
    fn epoch(&self) -> Option<u32> {
        match self {
            Self::Ready { epoch, .. }
            | Self::Inputs { epoch, .. }
            | Self::Check { epoch, .. }
            | Self::LobbyRequest { epoch, .. }
            | Self::LobbyNext { epoch, .. }
            | Self::Offer { epoch, .. } => Some(*epoch),
            _ => None,
        }
    }
}

impl Online {
    pub(super) fn receive(&mut self, control: bool, data: &str, now: f64) -> Result<(), String> {
        if data.len() > 1024 {
            return Err("Peer packet too large".into());
        }
        let message: Message = serde_json::from_str(data).map_err(|_| "Invalid peer packet")?;
        if matches!(message, Message::Inputs { .. }) == control {
            return Err("Unexpected peer channel".into());
        }
        self.receive_message(message, now)
    }

    pub(super) fn receive_message(&mut self, message: Message, now: f64) -> Result<(), String> {
        if let Some(epoch) = message.epoch() {
            if epoch < self.session.epoch {
                return Ok(());
            }
            if epoch > self.session.epoch && !matches!(message, Message::LobbyNext { .. }) {
                if self.session.pending_next == Some(epoch)
                    && matches!(message, Message::Ready { .. } | Message::Offer { .. })
                {
                    if self.session.deferred.len() >= 16 {
                        return Err("Too many pending lobby messages".into());
                    }
                    self.session.deferred.push(message);
                    return Ok(());
                }
                return Err("Unexpected future match epoch".into());
            }
        }
        match message {
            Message::Hello {
                build,
                rules,
                input_version,
                player,
            } => {
                if self.active
                    || self.agreement.is_none()
                    || build != env!("CF_BUILD_HASH")
                    || rules != env!("CF_RULES_HASH")
                    || input_version != creator_fighter::replay::INPUT_FORMAT_VERSION
                {
                    return Err("Game versions do not match".into());
                }
                let agreement = self.agreement.as_mut().unwrap();
                agreement.receive_offer(player)?;
                self.rollback = Some(Rollback::with_fighters(
                    self.local_player,
                    agreement.rules(),
                    agreement.characters(),
                )?);
                self.status = "online.ready_prompt";
            }
            Message::Ready {
                revisions,
                settings,
                stage,
                fighters,
                ..
            } => {
                if revisions
                    .iter()
                    .zip(self.session.revisions)
                    .any(|(offered, current)| *offered > current)
                {
                    return Err("Ready references a future player offer".into());
                }
                if revisions != self.session.revisions {
                    return Ok(());
                }
                self.agreement
                    .as_mut()
                    .ok_or("Missing player offer")?
                    .accept_remote_fighters(settings, &stage, &fighters)?;
                self.try_start();
            }
            Message::Inputs { frames, .. } => self
                .rollback
                .as_mut()
                .ok_or("Missing match")?
                .receive(&frames)?,
            Message::Check { tick, hash, .. } => {
                let hash = u64::from_str_radix(&hash, 16).map_err(|_| "Invalid checksum")?;
                let game = self.game().ok_or("Missing match")?;
                if tick > game.tick + 120 || self.remote_checks.len() >= 64 {
                    return Err("Invalid checksum window".into());
                }
                if let Some(old) = self.remote_checks.insert(tick, hash) {
                    if old != hash {
                        return Err("Conflicting checksum".into());
                    }
                }
            }
            Message::LobbyRequest { epoch, frames } => self.receive_lobby_request(epoch, frames)?,
            Message::LobbyNext { epoch, frames } => self.receive_lobby_next(epoch, frames)?,
            Message::Offer {
                revision, player, ..
            } => self.receive_offer_update(revision, player)?,
            Message::Ping { id } => self.send(true, &Message::Pong { id })?,
            Message::Pong { id } => {
                if let Some((pending, sent)) = self.pending_ping {
                    if pending == id {
                        self.ping_ms = ((now - sent) * 1000.0).clamp(0.0, 9999.0) as u32;
                        self.pending_ping = None;
                    }
                }
            }
        }
        self.check_sync()
    }
}
