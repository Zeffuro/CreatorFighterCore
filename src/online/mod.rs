pub mod invite;
mod postmatch;
mod setup;
mod wire;
use wire::Message;
pub mod smoke;
mod transport;
use creator_fighter::{
    netcode::{Advance, Rollback},
    Input, Match,
};
use setup::{Agreement, PlayerOffer};
use std::collections::BTreeMap;
use transport::{Transport, TransportEvent};

#[derive(Default)]
pub struct Online {
    transport: Option<Transport>,
    rollback: Option<Rollback>,
    pub room: String,
    pub room_entry: String,
    pub menu_choice: usize,
    pub status: &'static str,
    pub error: Option<String>,
    pub local_player: usize,
    pub ping_ms: u32,
    pub metrics_enabled: bool,
    active: bool,
    started: bool,
    last_remote: f64,
    last_ping: f64,
    ping_id: u32,
    pending_ping: Option<(u32, f64)>,
    last_check: Option<u64>,
    remote_checks: BTreeMap<u64, u64>,
    waiting: bool,
    offer: PlayerOffer,
    agreement: Option<Agreement>,
    last_poll: f64,
    hello_sent: bool,
    room_deadline: Option<f64>,
    room_extended: bool,
    session: postmatch::Session,
    #[cfg(test)]
    outbox: Option<std::cell::RefCell<Vec<(bool, String)>>>,
}

impl Online {
    pub fn open(&mut self, room: &str, now: f64, preferences: &crate::profile::PlayerSettings) {
        self.leave();
        self.menu_choice = 0;
        self.offer = PlayerOffer::from_profile(&preferences.clone().normalized());
        if let Err(error) = self.offer.validate() {
            self.fail(error);
            return;
        }
        self.status = "online.connecting";
        self.last_remote = now;
        self.transport = Some(Transport::start(room));
    }

    pub fn leave(&mut self) {
        self.transport = None;
        self.rollback = None;
        self.room.clear();
        self.active = false;
        self.waiting = false;
        self.started = false;
        self.error = None;
        self.remote_checks.clear();
        self.last_check = None;
        self.pending_ping = None;
        self.agreement = None;
        self.session = Default::default();
        self.hello_sent = false;
        self.room_deadline = None;
        self.room_extended = false;
        self.ping_ms = 0;
        self.status = "online.title";
    }

    pub fn active(&self) -> bool {
        self.active
    }
    pub fn waiting(&self) -> bool {
        self.waiting
    }
    pub fn connecting(&self) -> bool {
        self.has_transport() && !self.active
    }
    pub fn take_started(&mut self) -> bool {
        std::mem::take(&mut self.started)
    }
    pub fn game(&self) -> Option<&Match> {
        self.rollback.as_ref().map(Rollback::game)
    }
    pub fn can_ready(&self) -> bool {
        self.has_transport()
            && self.hello_sent
            && self
                .agreement
                .as_ref()
                .is_some_and(|a| a.remote.is_some() && !a.local_ready)
            && !self.active
            && !self.postmatch_pending()
    }
    pub fn local_ready(&self) -> bool {
        self.agreement.as_ref().is_some_and(|a| a.local_ready)
    }
    pub fn room_seconds_left(&self, now: f64) -> Option<u16> {
        if !self.connecting() || self.hello_sent {
            return None;
        }
        self.room_deadline
            .map(|deadline| (deadline - now).ceil().clamp(0.0, 1200.0) as u16)
    }

    pub fn can_extend_invite(&self) -> bool {
        self.connecting()
            && self.local_player == 0
            && !self.hello_sent
            && self.room_deadline.is_some()
            && !self.room_extended
    }

    pub fn extend_invite(&mut self) {
        if self.can_extend_invite() {
            if let Some(transport) = &self.transport {
                transport.extend();
            }
            self.room_extended = true;
        }
    }
    pub fn player_names(&self) -> [String; 2] {
        let names = self
            .agreement
            .as_ref()
            .map(Agreement::names)
            .unwrap_or_default();
        std::array::from_fn(|i| {
            if names[i].is_empty() {
                format!("PLAYER {}", i + 1)
            } else {
                names[i].clone()
            }
        })
    }
    pub fn match_rules(&self) -> creator_fighter::MatchRules {
        self.agreement
            .as_ref()
            .map_or(self.offer.settings, Agreement::rules)
    }
    pub fn stage_id(&self) -> &str {
        self.agreement
            .as_ref()
            .map_or(self.offer.stage.as_str(), Agreement::stage_id)
    }
    pub fn ready(&mut self) {
        if !self.can_ready() {
            return;
        }
        let result = self
            .agreement
            .as_mut()
            .ok_or_else(|| "Waiting for opponent".to_owned())
            .and_then(Agreement::accept_local)
            .and_then(|settings| {
                self.send(
                    true,
                    &Message::Ready {
                        epoch: self.session.epoch,
                        revisions: self.session.revisions,
                        settings,
                        stage: self.stage_id().to_owned(),
                        fighters: self.agreement.as_ref().unwrap().fighters(),
                    },
                )
            });
        if let Err(error) = result {
            self.fail(error);
        } else {
            self.try_start();
        }
    }
    fn try_start(&mut self) {
        if !self.active
            && self.rollback.is_some()
            && self.agreement.as_ref().is_some_and(Agreement::both_ready)
        {
            if self.metrics_enabled {
                if let Some(engine) = &mut self.rollback {
                    engine.enable_round_metrics();
                }
            }
            self.active = true;
            self.started = true;
            self.last_remote = self.last_poll;
            self.session.in_lobby = false;
            self.session.returned = false;
        }
    }
    pub fn stats(&self) -> (u64, u64) {
        self.rollback
            .as_ref()
            .map_or((0, 0), |r| (r.rollbacks(), r.stalls()))
    }

    pub fn confirmed_health(&self) -> Option<(u16, [i32; 2])> {
        self.rollback.as_ref().and_then(Rollback::confirmed_health)
    }

    pub fn confirmed_game(&self) -> Option<&Match> {
        self.rollback.as_ref().and_then(Rollback::confirmed_game)
    }
    pub fn round_metrics(&self) -> Option<&creator_fighter::combat::telemetry::RoundTelemetry> {
        self.rollback.as_ref().and_then(Rollback::round_metrics)
    }

    pub fn telemetry(&self) -> serde_json::Value {
        let (rollbacks, stalls) = self.stats();
        let checksum = self
            .rollback
            .as_ref()
            .and_then(Rollback::confirmed_checksum)
            .map(|(tick, hash)| (tick, format!("{hash:016x}")));
        serde_json::json!({
            "active": self.active, "connecting": self.connecting(), "room": self.room,
            "player": self.local_player, "ping": self.ping_ms, "rollbacks": rollbacks,
            "stalls": stalls, "tick": self.game().map(|g| g.tick), "checksum": checksum,
            "error": self.error, "build": env!("CF_BUILD_HASH"), "rules": env!("CF_RULES_HASH"),
            "canReady": self.can_ready(), "localReady": self.local_ready(),
            "helloSent": self.hello_sent, "peerOfferReceived": self.agreement.as_ref().is_some_and(|a| a.remote.is_some()),
            "roomSecondsLeft": self.room_seconds_left(self.last_poll),
            "canExtendInvite": self.can_extend_invite(),
            "roomEntry": self.room_entry,
            "names": self.player_names(), "matchRules": self.match_rules(),
            "fighters": self.agreement.as_ref().map(Agreement::fighters),
            "stage": self.stage_id(),
            "epoch": self.session.epoch, "offerRevisions": self.session.revisions,
            "canEditLobby": self.can_edit_lobby(), "postmatchPending": self.postmatch_pending(),
        })
    }

    pub fn disconnect(&mut self, message: String) {
        self.fail(message);
    }

    pub fn poll(&mut self, now: f64) {
        self.last_poll = now;
        let events = self
            .transport
            .as_ref()
            .map(Transport::poll)
            .unwrap_or_default();
        for event in events {
            let result = match event {
                TransportEvent::Room {
                    room,
                    player,
                    remaining_secs,
                } if player < 2 && (1..=1200).contains(&remaining_secs) => {
                    self.local_player = player;
                    self.room = room;
                    self.room_deadline = Some(now + f64::from(remaining_secs));
                    self.status = "online.waiting";
                    self.agreement = Some(Agreement::new(self.offer.clone(), player));
                    Ok(())
                }
                TransportEvent::Room { .. } => Err("Invalid room information".into()),
                TransportEvent::Extended { remaining_secs }
                    if self.local_player == 0
                        && !self.hello_sent
                        && (1..=1200).contains(&remaining_secs) =>
                {
                    self.room_deadline = Some(now + f64::from(remaining_secs));
                    self.status = "online.extended";
                    Ok(())
                }
                TransportEvent::Extended { .. } => Err("Invalid invite extension".into()),
                TransportEvent::Connected => {
                    self.status = "online.connected";
                    self.last_remote = now;
                    self.send(
                        true,
                        &Message::Hello {
                            build: env!("CF_BUILD_HASH").into(),
                            rules: env!("CF_RULES_HASH").into(),
                            input_version: creator_fighter::replay::INPUT_FORMAT_VERSION,
                            player: self.offer.clone(),
                        },
                    )
                    .map(|()| self.hello_sent = true)
                }
                TransportEvent::Packet { control, data } => {
                    self.last_remote = now;
                    self.receive(control, &data, now)
                }
                TransportEvent::Error { message } => Err(message),
            };
            if let Err(error) = result {
                self.fail(error);
                break;
            }
        }
        if let Err(error) = self.progress_lobby() {
            self.fail(error);
        }
        if self.active
            || (self.hello_sent
                && self.transport.is_some()
                && self.agreement.as_ref().is_some_and(|a| a.remote.is_some()))
        {
            if now - self.last_remote > 10.0 {
                self.fail("Opponent disconnected".into());
            } else if now - self.last_ping >= 1.0 {
                self.last_ping = now;
                self.ping_id = self.ping_id.wrapping_add(1);
                self.pending_ping = Some((self.ping_id, now));
                if let Err(error) = self.send(true, &Message::Ping { id: self.ping_id }) {
                    self.fail(error);
                }
            }
        }
    }

    fn fail(&mut self, message: String) {
        self.transport = None;
        self.active = false;
        self.started = false;
        self.status = "online.failed";
        self.error = Some(message.chars().take(180).collect());
    }

    fn send(&self, control: bool, message: &Message) -> Result<(), String> {
        let data = serde_json::to_string(message).map_err(|e| e.to_string())?;
        if data.len() > 1024 {
            return Err("Peer packet too large".into());
        }
        #[cfg(test)]
        if let Some(outbox) = &self.outbox {
            outbox.borrow_mut().push((control, data));
            return Ok(());
        }
        self.transport
            .as_ref()
            .ok_or("Connection closed")?
            .send(control, &data)
    }

    fn has_transport(&self) -> bool {
        #[cfg(test)]
        if self.outbox.is_some() {
            return true;
        }
        self.transport.is_some()
    }

    fn check_sync(&mut self) -> Result<(), String> {
        let Some(engine) = &self.rollback else {
            return Ok(());
        };
        let ready: Vec<_> = self
            .remote_checks
            .iter()
            .filter_map(|(&tick, &hash)| engine.checksum_at(tick).map(|local| (tick, hash, local)))
            .collect();
        for (tick, remote, local) in ready {
            if remote != local {
                return Err("Match lost synchronization".into());
            }
            self.remote_checks.remove(&tick);
        }
        Ok(())
    }

    pub fn step(&mut self, local: Input) -> Result<Advance, String> {
        let engine = self.rollback.as_mut().ok_or("Missing match")?;
        let advance = engine.advance(local)?;
        self.waiting = !advance.advanced;
        let frames = engine.pending_packet();
        let checksum = engine.confirmed_checksum();
        self.send(
            false,
            &Message::Inputs {
                epoch: self.session.epoch,
                frames,
            },
        )?;
        if let Some((tick, hash)) = checksum {
            if tick >= self.last_check.map_or(0, |last| last + 60) {
                self.last_check = Some(tick);
                self.send(
                    true,
                    &Message::Check {
                        epoch: self.session.epoch,
                        tick,
                        hash: format!("{hash:016x}"),
                    },
                )?;
            }
        }
        self.check_sync()?;
        Ok(advance)
    }
}

#[cfg(test)]
mod character_tests;
#[cfg(test)]
mod postmatch_tests;
#[cfg(test)]
mod tests;
