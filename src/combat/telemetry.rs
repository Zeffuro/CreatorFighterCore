//! Optional observers for confirmed simulation steps; never part of rollback state.
use std::collections::BTreeMap;

use serde::Serialize;

use super::{AttackId, Event, Fighter, Match, Phase, ThrowPose, ARENA_LEFT, ARENA_RIGHT};

#[path = "telemetry_intervals.rs"]
mod intervals;
pub use intervals::{AttackIntervals, ContactInterval, IntervalKind};
#[path = "telemetry_meter.rs"]
mod meter;
use meter::{MeterOrigin, MeterOrigins};
#[cfg(test)]
#[path = "telemetry_route_tests.rs"]
mod route_tests;

const MAX_ROUTES: usize = 256;
const MAX_ROUTE_CONTACTS: usize = 32;
const MAX_ROUNDS: usize = 64;
pub const NEUTRAL_RESET_TICKS: u16 = 6;

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct PlayerMetrics {
    pub actionable_ticks: u64,
    pub victim_lockout_ticks: u64,
    pub block_lockout_ticks: u64,
    pub chosen_commitment_ticks: u64,
    pub chosen_recovery_ticks: u64,
    pub meter_spent: f64,
    pub meter_gained: f64,
    pub attacks_started: u64,
    pub started_attacks: BTreeMap<String, u64>,
    pub blocked_starters: u64,
    pub whiffs: u64,
    pub interrupted_attempts: u64,
    pub ambiguous_projectile_expiries: u64,
    pub unresolved_attempts: u64,
    pub damage_dealt: i64,
    pub starter_damage: BTreeMap<String, i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct RouteMetrics {
    pub player: usize,
    pub starter: String,
    pub contacts: Vec<String>,
    pub omitted_contacts: u64,
    pub damage: i64,
    pub first_tick: u64,
    pub last_tick: u64,
    pub starting_meter: f32,
    pub meter_observed_from_start: bool,
    pub meter_spent: f64,
    pub meter_gained: f64,
    pub ending_meter: f32,
    pub first_defender_actionable_tick: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct RoundMetrics {
    pub round: u16,
    pub fighting_ticks: u64,
    pub ordinary_hitstop_ticks: u64,
    pub meaningful_exchanges: u64,
    pub players: [PlayerMetrics; 2],
    pub routes: Vec<RouteMetrics>,
    pub omitted_routes: u64,
    pub complete: bool,
    pub observed_from_start: bool,
    pub end_reason: Option<String>,
    pub remaining_hp: [i32; 2],
    pub remaining_meter: [f32; 2],
}

#[derive(Clone, Copy, Debug)]
struct Attempt {
    id: AttackId,
    connected: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct RoundTelemetry {
    pub current: Option<RoundMetrics>,
    pub completed: Vec<RoundMetrics>,
    pub omitted_rounds: u64,
    pub observation_error: Option<String>,
    pub intervals: AttackIntervals,
    #[serde(skip)]
    route_meters: [Option<MeterOrigin>; 2],
    #[serde(skip)]
    meter_origins: MeterOrigins,
    #[serde(skip)]
    last_tick: Option<u64>,
    #[serde(skip)]
    routes: [Option<RouteMetrics>; 2],
    #[serde(skip)]
    attempts: [Option<Attempt>; 2],
    #[serde(skip)]
    neutral_ticks: u16,
    #[serde(skip)]
    exchange_open: bool,
    #[serde(skip)]
    fighting_start: Option<u64>,
}

/// State at the beginning of a step, before any input is consumed.
pub fn independently_actionable(game: &Match, player: usize) -> bool {
    let f = &game.fighters[player];
    game.phase == Phase::Fighting
        && game.hitstop == 0
        && f.hp > 0
        && f.stun == 0
        && f.knockdown == 0
        && f.attack.is_none()
        && f.taunt == 0
        && f.throw_pose.is_none()
}

fn victim_lockout(f: &Fighter) -> bool {
    f.knockdown > 0
        || (f.stun > 0 && !f.blockstun)
        || matches!(f.throw_pose, Some(ThrowPose::Victim(_)))
}

impl RoundTelemetry {
    pub fn latest_interval(&self, player: usize) -> Option<&ContactInterval> {
        if self.observation_error.is_some() {
            return None;
        }
        self.intervals.latest.get(player)?.as_ref()
    }

    pub fn latest_route(&self, player: usize) -> Option<&RouteMetrics> {
        if self.observation_error.is_some() {
            return None;
        }
        self.routes.get(player)?.as_ref().or_else(|| {
            self.current
                .as_ref()?
                .routes
                .iter()
                .rev()
                .find(|route| route.player == player)
        })
    }

    /// Supply every confirmed step in order. Duplicate deliveries are ignored.
    pub fn observe(&mut self, before: &Match, after: &Match) -> Result<bool, &'static str> {
        self.observe_confirmed(before, after, &after.events)
    }

    pub fn observe_confirmed(
        &mut self,
        before: &Match,
        after: &Match,
        events: &[Event],
    ) -> Result<bool, &'static str> {
        if after.tick != before.tick + 1 {
            self.observation_error = Some("nonadjacent observation; reset observer".into());
            self.intervals = AttackIntervals::default();
            return Err("telemetry requires adjacent pre/post simulation states");
        }
        if self.last_tick.is_some_and(|last| after.tick <= last) {
            return Ok(false);
        }
        if self.last_tick.is_some_and(|last| before.tick != last) {
            self.observation_error = Some("missing confirmed step; reset observer".into());
            self.intervals = AttackIntervals::default();
            return Err("telemetry requires every confirmed step; reset after a new session");
        }
        if self.observation_error.is_some() {
            return Err("telemetry observer is invalid; reset before observing more steps");
        }
        self.last_tick = Some(after.tick);
        self.intervals.observe(before, after, events);
        if before.phase != Phase::Fighting {
            if after.phase == Phase::Fighting {
                self.fighting_start = Some(after.tick);
            }
            return Ok(true);
        }
        if self.current.is_none() {
            self.current = Some(RoundMetrics {
                round: before.round,
                observed_from_start: before.tick == 0 || self.fighting_start == Some(before.tick),
                ..RoundMetrics::default()
            });
        }
        let round = self.current.as_mut().unwrap();
        round.fighting_ticks += 1;
        round.ordinary_hitstop_ticks += u64::from(before.hitstop > 0);
        for player in 0..2 {
            let f = &before.fighters[player];
            let metrics = &mut round.players[player];
            metrics.actionable_ticks += u64::from(independently_actionable(before, player));
            if f.hp > 0 {
                let victim = victim_lockout(f);
                let blocked = f.stun > 0 && f.blockstun && !victim;
                metrics.victim_lockout_ticks += u64::from(victim);
                metrics.block_lockout_ticks += u64::from(blocked);
                metrics.chosen_commitment_ticks += u64::from(
                    !victim
                        && !blocked
                        && (f.attack.is_some()
                            || f.taunt > 0
                            || matches!(f.throw_pose, Some(ThrowPose::Attacker(_)))),
                );
                metrics.chosen_recovery_ticks += u64::from(
                    !victim
                        && !blocked
                        && f.attack.is_some_and(|a| {
                            a.spec().phase(a.tick) == super::AttackPhase::Recovery
                        }),
                );
            }
        }
        let neutral =
            (0..2).all(|p| independently_actionable(before, p)) && before.projectiles.is_empty();
        self.neutral_ticks = if neutral {
            self.neutral_ticks.saturating_add(1)
        } else {
            0
        };
        if self.neutral_ticks >= NEUTRAL_RESET_TICKS {
            self.exchange_open = false;
        }
        let mut spent = [0.0_f64; 2];
        for event in events {
            match *event {
                Event::AttackStarted { player, id } => {
                    self.meter_origins.start(before, player, id);
                    let metrics = &mut self.current.as_mut().unwrap().players[player];
                    metrics.attacks_started += 1;
                    *metrics
                        .started_attacks
                        .entry(format!("{id:?}"))
                        .or_default() += 1;
                    spent[player] += f64::from(id.spec().meter_cost);
                    self.attempts[player] = Some(Attempt {
                        id,
                        connected: false,
                    });
                }
                Event::Hit {
                    attacker,
                    attack_id,
                    blocked,
                    damage,
                    combo_hit,
                    ..
                } => {
                    self.contact(after.tick, attacker, attack_id, blocked, damage, combo_hit);
                }
                Event::ThrowCapture { attacker, .. } => {
                    if let Some(attempt) = &mut self.attempts[attacker] {
                        attempt.connected = true;
                    }
                }
                Event::ThrowRelease { attacker, .. } => {
                    let damage = before.fighters[1 - attacker].hp - after.fighters[1 - attacker].hp;
                    self.contact(after.tick, attacker, AttackId::Throw, false, damage, 1);
                }
                _ => {}
            }
        }
        for (player, amount) in spent.into_iter().enumerate() {
            let metrics = &mut self.current.as_mut().unwrap().players[player];
            metrics.meter_spent += amount;
            let retained_gain = f64::from(after.fighters[player].energy)
                - f64::from(before.fighters[player].energy)
                + amount;
            metrics.meter_gained += retained_gain.max(0.0);
            if let Some(meter) = &mut self.route_meters[player] {
                meter.spent += amount;
                meter.gained += retained_gain.max(0.0);
                if let Some(route) = &mut self.routes[player] {
                    route.starting_meter = meter.starting;
                    route.meter_observed_from_start = meter.known;
                    route.meter_spent = meter.spent;
                    route.meter_gained = meter.gained;
                    route.ending_meter = after.fighters[player].energy;
                }
            }
            self.meter_origins
                .advance(after, player, amount, retained_gain.max(0.0));
            self.finish_attempt(before, after, player);
            self.projectile_expiries(before, after, events, player);
            if !after.combos[player].active {
                if independently_actionable(after, 1 - player) {
                    if let Some(route) = &mut self.routes[player] {
                        route.first_defender_actionable_tick = Some(after.tick);
                    }
                }
                self.finish_route(player);
            }
        }
        self.current.as_mut().unwrap().remaining_hp = after.fighters.each_ref().map(|f| f.hp);
        self.current.as_mut().unwrap().remaining_meter =
            after.fighters.each_ref().map(|f| f.energy);
        if after.phase != Phase::Fighting {
            for player in 0..2 {
                self.finish_route(player);
                if self.attempts[player].take().is_some() {
                    self.current.as_mut().unwrap().players[player].unresolved_attempts += 1;
                }
            }
            let mut round = self.current.take().unwrap();
            round.complete = true;
            round.end_reason = Some(
                if round.remaining_hp.contains(&0) {
                    "ko"
                } else {
                    "timeout"
                }
                .into(),
            );
            if self.completed.len() == MAX_ROUNDS {
                self.completed.remove(0);
                self.omitted_rounds += 1;
            }
            self.completed.push(round);
            self.neutral_ticks = 0;
            self.exchange_open = false;
        }
        Ok(true)
    }

    fn contact(
        &mut self,
        tick: u64,
        player: usize,
        id: AttackId,
        blocked: bool,
        damage: i32,
        combo_hit: u16,
    ) {
        let origin = self.meter_origins.contact(player, id);
        if let Some(active) = &mut self.route_meters[player] {
            if origin.is_none_or(|origin| !origin.known || origin.start_tick < active.start_tick) {
                active.known = false;
                if let Some(route) = &mut self.routes[player] {
                    route.meter_observed_from_start = false;
                }
            }
        }
        if let Some(attempt) = &mut self.attempts[player] {
            if attempt.id == id {
                attempt.connected = true;
            }
        }
        if blocked {
            self.finish_route(player);
            let round = self.current.as_mut().unwrap();
            round.players[player].blocked_starters += 1;
            round.players[player].damage_dealt += i64::from(damage);
            return;
        }
        let round = self.current.as_mut().unwrap();
        if !self.exchange_open {
            round.meaningful_exchanges += 1;
            self.exchange_open = true;
        }
        self.neutral_ticks = 0;
        let continuing = combo_hit > 1;
        if !continuing {
            self.finish_route(player);
            self.route_meters[player] = origin;
        }
        let name = format!("{id:?}");
        let route = self.routes[player].get_or_insert_with(|| RouteMetrics {
            player,
            starter: name.clone(),
            first_tick: tick,
            ..RouteMetrics::default()
        });
        if route.contacts.len() < MAX_ROUTE_CONTACTS {
            route.contacts.push(name);
        } else {
            route.omitted_contacts += 1;
        }
        route.damage += i64::from(damage);
        route.last_tick = tick;
        self.current.as_mut().unwrap().players[player].damage_dealt += i64::from(damage);
    }

    fn finish_route(&mut self, player: usize) {
        let Some(route) = self.routes[player].take() else {
            return;
        };
        self.route_meters[player] = None;
        let round = self.current.as_mut().unwrap();
        *round.players[player]
            .starter_damage
            .entry(route.starter.clone())
            .or_default() += route.damage;
        if round.routes.len() < MAX_ROUTES {
            round.routes.push(route);
        } else {
            round.omitted_routes += 1;
        }
    }

    fn finish_attempt(&mut self, before: &Match, after: &Match, player: usize) {
        let Some(attempt) = self.attempts[player] else {
            return;
        };
        let round = self.current.as_mut().unwrap();
        if attempt.connected {
            self.attempts[player] = None;
        } else if let Some(attack) = after.fighters[player].attack.filter(|a| a.id == attempt.id) {
            let spec = attack.spec();
            if attempt.id.move_kind() == super::Move::Solar && attack.tick > spec.startup {
                self.attempts[player] = None;
            } else if attack.tick > spec.startup + spec.active {
                round.players[player].whiffs += 1;
                self.attempts[player] = None;
            }
        } else if after.phase == Phase::Fighting {
            let active_completed = before.hitstop == 0
                && before.fighters[player].attack.is_some_and(|a| {
                    a.id == attempt.id && a.tick >= a.spec().startup + a.spec().active
                });
            if active_completed && attempt.id != AttackId::Solar {
                round.players[player].whiffs += 1;
            } else {
                round.players[player].interrupted_attempts += 1;
            }
            self.attempts[player] = None;
        }
    }

    fn projectile_expiries(
        &mut self,
        before: &Match,
        after: &Match,
        events: &[Event],
        player: usize,
    ) {
        let round = self.current.as_mut().unwrap();
        if before.hitstop == 0 && after.phase == Phase::Fighting {
            for projectile in before.projectiles.iter().filter(|p| p.owner == player) {
                let x = projectile.x + projectile.direction * 5.4;
                let expired =
                    projectile.life <= 1 || x <= ARENA_LEFT - 96.0 || x >= ARENA_RIGHT + 96.0;
                let contacted = events.iter().any(|e| {
                    matches!(e,
                    Event::Hit { attacker, attack_id, .. }
                    if *attacker == player && attack_id.move_kind() == super::Move::Solar)
                });
                if expired && contacted {
                    round.players[player].ambiguous_projectile_expiries += 1;
                } else if expired {
                    round.players[player].whiffs += 1;
                }
            }
        }
    }
}
