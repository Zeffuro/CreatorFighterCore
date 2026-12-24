use std::collections::BTreeMap;

use crate::{
    replay::{pack_input, predicted_input, unpack_input, Snapshot},
    CharacterId, Event, Input, Match, MatchRules,
};

pub const INPUT_DELAY: u64 = 2;
pub const MAX_PREDICTION: u64 = 8;
pub const HISTORY_FRAMES: u64 = 240;
// Cover both eight-frame prediction windows, two-frame delay, and loss recovery headroom.
pub const REDUNDANCY_FRAMES: usize = 24;
const MAX_FUTURE: u64 = 120;
const MAX_PACKET_FRAMES: usize = 32;

pub struct Advance {
    pub advanced: bool,
    pub events: Vec<Event>,
}

struct Frame {
    before: Snapshot,
    remote: u16,
    events: Vec<Event>,
}

pub struct Rollback {
    game: Match,
    local_player: usize,
    local: BTreeMap<u64, u16>,
    remote: BTreeMap<u64, u16>,
    frames: BTreeMap<u64, Frame>,
    checksums: BTreeMap<u64, u64>,
    remote_frontier: u64,
    next_confirm: u64,
    effects: Vec<Event>,
    rollbacks: u64,
    stalls: u64,
    metrics: Option<crate::combat::telemetry::RoundTelemetry>,
}

impl Rollback {
    pub fn new(local_player: usize) -> Result<Self, String> {
        Self::with_rules(local_player, MatchRules::default())
    }

    pub fn with_rules(local_player: usize, rules: MatchRules) -> Result<Self, String> {
        Self::with_fighters(local_player, rules, [CharacterId::Striker; 2])
    }

    pub fn with_fighters(
        local_player: usize,
        rules: MatchRules,
        characters: [CharacterId; 2],
    ) -> Result<Self, String> {
        if local_player > 1 {
            return Err("local player must be 0 or 1".into());
        }
        rules.validate()?;
        let neutral: BTreeMap<u64, u16> = (0..INPUT_DELAY).map(|tick| (tick, 0)).collect();
        Ok(Self {
            game: Match::with_fighters(rules, characters),
            local_player,
            local: neutral.clone(),
            remote: neutral,
            frames: BTreeMap::new(),
            checksums: BTreeMap::new(),
            remote_frontier: INPUT_DELAY,
            next_confirm: 0,
            effects: Vec::new(),
            rollbacks: 0,
            stalls: 0,
            metrics: None,
        })
    }

    pub fn game(&self) -> &Match {
        &self.game
    }
    pub fn enable_round_metrics(&mut self) {
        self.metrics = Some(Default::default());
    }

    pub fn round_metrics(&self) -> Option<&crate::combat::telemetry::RoundTelemetry> {
        self.metrics.as_ref()
    }
    pub fn confirmed_tick(&self) -> Option<u64> {
        self.next_confirm.checked_sub(1)
    }

    pub fn confirmed_game(&self) -> Option<&Match> {
        self.confirmed_tick()?;
        if self.next_confirm == self.game.tick {
            Some(&self.game)
        } else {
            self.frames
                .get(&self.next_confirm)
                .map(|frame| frame.before.state())
        }
    }

    pub fn confirmed_health(&self) -> Option<(u16, [i32; 2])> {
        self.confirmed_game().map(|game| {
            (
                game.round,
                game.fighters.each_ref().map(|fighter| fighter.hp),
            )
        })
    }
    pub fn rollbacks(&self) -> u64 {
        self.rollbacks
    }
    pub fn stalls(&self) -> u64 {
        self.stalls
    }
    pub fn checksum_at(&self, tick: u64) -> Option<u64> {
        self.checksums.get(&tick).copied()
    }
    pub fn confirmed_checksum(&self) -> Option<(u64, u64)> {
        let tick = self.confirmed_tick()?;
        Some((tick, self.checksum_at(tick)?))
    }

    pub fn pending_packet(&self) -> Vec<(u64, u16)> {
        let mut packet: Vec<_> = self
            .local
            .iter()
            .rev()
            .take(REDUNDANCY_FRAMES)
            .map(|(&t, &b)| (t, b))
            .collect();
        packet.reverse();
        packet
    }

    pub fn receive(&mut self, inputs: &[(u64, u16)]) -> Result<(), String> {
        if inputs.len() > MAX_PACKET_FRAMES {
            return Err("input packet exceeds 32 frames".into());
        }
        let oldest = self.game.tick.saturating_sub(HISTORY_FRAMES);
        let mut incoming = BTreeMap::new();
        for &(tick, bits) in inputs {
            let bits = pack_input(unpack_input(bits).map_err(str::to_owned)?);
            if tick < oldest {
                return Err("input frame is older than retained history".into());
            }
            if tick > self.game.tick.saturating_add(MAX_FUTURE) {
                return Err("input frame is too far in the future".into());
            }
            if self.remote.get(&tick).is_some_and(|&old| old != bits)
                || incoming.insert(tick, bits).is_some_and(|old| old != bits)
            {
                return Err("authoritative input cannot be rewritten".into());
            }
        }
        let correction = incoming.iter().find_map(|(&tick, &bits)| {
            self.frames
                .get(&tick)
                .filter(|frame| frame.remote != bits)
                .map(|_| tick)
        });
        self.remote.extend(incoming);
        while self.remote.contains_key(&self.remote_frontier) {
            self.remote_frontier += 1;
        }
        if let Some(tick) = correction {
            self.resimulate(tick)?;
        }
        self.confirm();
        Ok(())
    }

    pub fn advance(&mut self, input: Input) -> Result<Advance, String> {
        let tick = self.game.tick;
        let advanced = tick < self.remote_frontier.saturating_add(MAX_PREDICTION);
        if advanced {
            let scheduled = tick.checked_add(INPUT_DELAY).ok_or("input tick overflow")?;
            self.local
                .entry(scheduled)
                .or_insert_with(|| pack_input(input));
            let previous = tick
                .checked_sub(1)
                .and_then(|t| self.frames.get(&t))
                .map_or(0, |frame| frame.remote);
            self.step(previous)?;
            self.confirm();
            self.prune();
        } else {
            self.stalls += 1;
        }
        Ok(Advance {
            advanced,
            events: std::mem::take(&mut self.effects),
        })
    }

    fn step(&mut self, previous_remote: u16) -> Result<(), String> {
        let tick = self.game.tick;
        let local = *self.local.get(&tick).ok_or("missing local input history")?;
        let remote =
            self.remote.get(&tick).copied().unwrap_or_else(|| {
                pack_input(predicted_input(unpack_input(previous_remote).unwrap()))
            });
        let mut inputs = [Input::default(); 2];
        inputs[self.local_player] = unpack_input(local).map_err(str::to_owned)?;
        inputs[1 - self.local_player] = unpack_input(remote).map_err(str::to_owned)?;
        let before = Snapshot::capture(&self.game);
        self.game.step(inputs);
        let events = std::mem::take(&mut self.game.events);
        self.frames.insert(
            tick,
            Frame {
                before,
                remote,
                events,
            },
        );
        Ok(())
    }

    fn resimulate(&mut self, tick: u64) -> Result<(), String> {
        let end = self.game.tick;
        self.game = self
            .frames
            .get(&tick)
            .ok_or("missing rollback snapshot")?
            .before
            .restore();
        let mut previous = tick
            .checked_sub(1)
            .and_then(|t| self.frames.get(&t))
            .map_or(0, |frame| frame.remote);
        while self.game.tick < end {
            let frame = self.game.tick;
            self.step(previous)?;
            previous = self.frames[&frame].remote;
        }
        self.rollbacks += 1;
        Ok(())
    }

    fn confirm(&mut self) {
        while self.next_confirm < self.game.tick && self.remote.contains_key(&self.next_confirm) {
            let tick = self.next_confirm;
            self.effects.extend_from_slice(&self.frames[&tick].events);
            let after = self.frames.get(&(tick + 1)).map_or_else(
                || Snapshot::capture(&self.game),
                |frame| frame.before.clone(),
            );
            if let Some(metrics) = &mut self.metrics {
                let frame = &self.frames[&tick];
                // Only authoritative, contiguous frames reach this observer.
                let result =
                    metrics.observe_confirmed(frame.before.state(), after.state(), &frame.events);
                debug_assert!(result.is_ok(), "confirmed metrics frame gap");
            }
            self.checksums.insert(tick, checksum(&after));
            self.next_confirm += 1;
        }
    }

    fn prune(&mut self) {
        let oldest = self.game.tick.saturating_sub(HISTORY_FRAMES);
        self.frames.retain(|&tick, _| tick >= oldest);
        self.local.retain(|&tick, _| tick >= oldest);
        self.remote.retain(|&tick, _| tick >= oldest);
        self.checksums.retain(|&tick, _| tick >= oldest);
    }
}

fn checksum(snapshot: &Snapshot) -> u64 {
    format!("{snapshot:?}")
        .bytes()
        .fold(0xcbf29ce484222325u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
        })
}

#[cfg(test)]
mod confirmed_presentation_tests;
#[cfg(test)]
mod tests;

#[cfg(test)]
mod directional_tests;

#[cfg(test)]
mod metrics_tests;
#[cfg(test)]
mod powerhouse_tests;
