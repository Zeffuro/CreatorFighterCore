use creator_fighter::{Event, Fighter, Match, Move, Phase, MAX_HP};

#[derive(Clone, Copy, Debug)]
struct HealthChip {
    hp: i32,
    trail: f32,
    hold: u8,
    drain: u8,
}

impl HealthChip {
    fn new(hp: i32) -> Self {
        Self {
            hp,
            trail: hp as f32,
            hold: 0,
            drain: 0,
        }
    }

    fn confirm(&mut self, hp: i32) {
        if hp < self.hp {
            self.hold = 6;
            self.drain = 18;
        } else if hp > self.hp {
            *self = Self::new(hp);
        }
        self.hp = hp;
    }

    fn advance(&mut self) {
        if self.hold > 0 {
            self.hold -= 1;
        } else if self.drain > 0 {
            self.trail += (self.hp as f32 - self.trail) / self.drain as f32;
            self.drain -= 1;
            if self.drain == 0 {
                self.trail = self.hp as f32;
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    pub x: f32,
    pub y: f32,
    pub direction: f32,
    pub kind: Move,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TerminalMarker {
    pub contact: Contact,
    pub ko_emphasis: f32,
    elapsed: u16,
    tail: u16,
}

impl TerminalMarker {
    pub fn opacity(self) -> f32 {
        1.0 - self.elapsed as f32 / self.tail as f32
    }
}

#[derive(Default)]
pub struct Feedback {
    pub terminal: Option<TerminalMarker>,
    contact: Option<Contact>,
    knockout_round: Option<u16>,
    last_advanced_tick: Option<u64>,
    health: Option<(u16, [HealthChip; 2])>,
}

impl Feedback {
    // Call once after an actual simulation step, before presenting its events.
    pub fn advance(&mut self, game: &Match, previous_hitstop: u16) {
        if self.last_advanced_tick == Some(game.tick) {
            return;
        }
        self.last_advanced_tick = Some(game.tick);
        if let Some((_, health)) = &mut self.health {
            for chip in health {
                chip.advance();
            }
        }
        if !matches!(game.phase, Phase::RoundEnd { .. } | Phase::MatchEnd { .. }) {
            self.terminal = None;
            if self.knockout_round.is_some_and(|round| round != game.round) {
                self.contact = None;
                self.knockout_round = None;
            }
        }
        if previous_hitstop == 0 {
            if let Some(marker) = &mut self.terminal {
                marker.elapsed += 1;
                if marker.elapsed == marker.tail {
                    self.terminal = None;
                }
            }
        }
    }

    pub fn confirm_health(&mut self, round: u16, hp: [i32; 2]) {
        let hp = hp.map(|value| value.clamp(0, MAX_HP));
        if let Some((previous_round, health)) = &mut self.health {
            if *previous_round == round {
                for (chip, hp) in health.iter_mut().zip(hp) {
                    chip.confirm(hp);
                }
                return;
            }
        }
        self.health = Some((round, hp.map(HealthChip::new)));
    }

    pub fn health_hp(&self, side: usize, fallback: i32) -> i32 {
        self.health
            .as_ref()
            .map_or(fallback, |(_, chips)| chips[side].hp)
    }

    pub fn health_chip(&self, side: usize, display_hp: i32) -> Option<(f32, f32)> {
        let chip = self.health.as_ref()?.1[side];
        let start = display_hp.max(chip.hp).clamp(0, MAX_HP) as f32;
        (chip.trail > start).then_some((start / MAX_HP as f32, chip.trail / MAX_HP as f32))
    }

    pub fn confirm(&mut self, events: &[Event], round: u16) {
        for event in events {
            match *event {
                Event::Hit {
                    x,
                    y,
                    direction,
                    kind,
                    blocked: false,
                    ..
                } => {
                    self.contact = Some(Contact {
                        x,
                        y,
                        direction,
                        kind,
                    });
                }
                Event::ThrowRelease {
                    x, y, direction, ..
                } => {
                    self.contact = Some(Contact {
                        x,
                        y,
                        direction,
                        kind: Move::Throw,
                    });
                }
                Event::Knockout { match_end } if self.knockout_round != Some(round) => {
                    self.knockout_round = Some(round);
                    self.terminal = self.contact.map(|contact| TerminalMarker {
                        contact,
                        ko_emphasis: ko_emphasis(match_end),
                        elapsed: 0,
                        tail: if match_end { 9 } else { 6 },
                    });
                }
                _ => {}
            }
        }
    }
}

pub fn ko_emphasis(match_end: bool) -> f32 {
    if match_end {
        1.35
    } else {
        1.20
    }
}

pub fn bounded_emphasis(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(1.0, 1.35)
    } else {
        1.0
    }
}

pub fn meter_echo(fighter: &Fighter) -> Option<(f32, f32)> {
    let attack = fighter.attack?;
    if attack.tick > 10 || !matches!(attack.kind, Move::Solar | Move::SolarClub) {
        return None;
    }
    let start = fighter.energy.clamp(0.0, 100.0);
    let end = (start + attack.kind.meter_cost()).min(100.0);
    (end > start).then_some((start / 100.0, end / 100.0))
}

pub fn meter_echo_treatment(fighter: &Fighter, candidate: bool) -> Option<(f32, bool)> {
    meter_echo(fighter)?;
    let tick = fighter.attack?.tick;
    let opacity = if candidate {
        0.95 - 0.3 * tick.saturating_sub(2) as f32 / 8.0
    } else {
        0.65
    };
    Some((opacity, candidate))
}

#[cfg(test)]
mod tests {
    use super::*;
    use creator_fighter::{replay::Snapshot, Attack, HitLevel, Input, ARENA_LEFT, ARENA_RIGHT};

    fn contact(kind: Move, x: f32, direction: f32) -> Event {
        Event::Hit {
            attacker: 0,
            attack_id: creator_fighter::AttackId::from_move(kind, creator_fighter::HitLevel::Mid),
            damage: kind.damage(),
            combo_hit: 1,
            x,
            y: 100.0,
            direction,
            kind,
            blocked: false,
        }
    }

    fn command(kind: Move) -> Input {
        Input {
            light: kind == Move::Light,
            kick: kind == Move::Kick,
            heavy: kind == Move::Heavy,
            special: kind == Move::Solar,
            special2: kind == Move::SolarClub,
            throw: kind == Move::Throw,
            ..Input::default()
        }
    }

    #[test]
    fn actual_lethal_contacts_are_presented_once_without_changing_any_snapshot() {
        for kind in [
            Move::Light,
            Move::Kick,
            Move::Heavy,
            Move::Solar,
            Move::SolarClub,
            Move::Throw,
        ] {
            for attacker in 0..2 {
                for direction in [-1.0, 1.0] {
                    for center in [ARENA_LEFT + 30.0, 512.0, ARENA_RIGHT - 30.0] {
                        for match_end in [false, true] {
                            let mut game = Match::new();
                            game.phase = Phase::Fighting;
                            game.wins[attacker] = u8::from(match_end);
                            game.fighters[attacker].x = center - direction * 30.0;
                            game.fighters[1 - attacker].x = center + direction * 30.0;
                            game.fighters[attacker].facing = direction;
                            game.fighters[1 - attacker].facing = -direction;
                            game.fighters[1 - attacker].hp = 1;
                            let mut baseline = game.clone();
                            let mut feedback = Feedback::default();
                            let mut knockout_count = 0;
                            for tick in 0..110 {
                                let mut inputs = [Input::default(); 2];
                                if tick == 0 {
                                    inputs[attacker] = command(kind);
                                }
                                let previous_hitstop = game.hitstop;
                                game.step(inputs);
                                baseline.step(inputs);
                                feedback.advance(&game, previous_hitstop);
                                feedback.confirm(&game.events, game.round);
                                if game
                                    .events
                                    .iter()
                                    .any(|event| matches!(event, Event::Knockout { .. }))
                                {
                                    knockout_count += 1;
                                    let marker = feedback.terminal.unwrap();
                                    assert_eq!(marker.contact.kind, kind);
                                    assert_eq!(
                                        marker.contact.direction,
                                        if kind == Move::Throw {
                                            -direction
                                        } else {
                                            direction
                                        }
                                    );
                                    assert_eq!(marker.ko_emphasis, ko_emphasis(match_end));
                                }
                                for fighter in &game.fighters {
                                    let _ = meter_echo(fighter);
                                }
                                assert_eq!(Snapshot::capture(&game), Snapshot::capture(&baseline));
                            }
                            assert_eq!(
                                knockout_count, 1,
                                "{kind:?} slot{attacker} facing{direction} center{center}"
                            );
                            assert!(feedback.terminal.is_none());
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn terminal_contacts_hold_through_freeze_and_release_for_exact_simulation_ticks() {
        for kind in [
            Move::Light,
            Move::Kick,
            Move::Heavy,
            Move::Solar,
            Move::SolarClub,
        ] {
            for match_end in [false, true] {
                for direction in [-1.0, 1.0] {
                    for x in [24.0, 512.0, 1000.0] {
                        let mut game = Match::new();
                        game.phase = Phase::RoundEnd {
                            ticks: 120,
                            winner: Some(0),
                        };
                        game.hitstop = kind.hitstop(false).max(if match_end { 12 } else { 10 });
                        let mut feedback = Feedback::default();
                        feedback.confirm(
                            &[contact(kind, x, direction), Event::Knockout { match_end }],
                            game.round,
                        );
                        let marker = feedback.terminal.unwrap();
                        assert_eq!(
                            marker.contact,
                            Contact {
                                x,
                                y: 100.0,
                                direction,
                                kind
                            }
                        );
                        assert_eq!(marker.ko_emphasis, ko_emphasis(match_end));
                        while game.hitstop > 0 {
                            let previous_hitstop = game.hitstop;
                            game.step([Input::default(); 2]);
                            feedback.advance(&game, previous_hitstop);
                            assert_eq!(feedback.terminal.unwrap().opacity(), 1.0);
                        }
                        let tail = if match_end { 9 } else { 6 };
                        for elapsed in 1..=tail {
                            game.step([Input::default(); 2]);
                            feedback.advance(&game, 0);
                            if elapsed == tail {
                                assert!(feedback.terminal.is_none());
                            } else {
                                assert_eq!(
                                    feedback.terminal.unwrap().opacity(),
                                    1.0 - elapsed as f32 / tail as f32
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn confirmed_duplicates_and_render_stalls_cannot_restart_or_age_terminal_markers() {
        let mut feedback = Feedback::default();
        let events = [
            contact(Move::Heavy, 500.0, -1.0),
            Event::Knockout { match_end: false },
        ];
        feedback.confirm(&events, 1);
        let initial = feedback.terminal;
        for _ in 0..120 {
            feedback.confirm(&events, 1);
            assert_eq!(feedback.terminal, initial);
        }
        let mut game = Match::new();
        game.phase = Phase::RoundEnd {
            ticks: 100,
            winner: Some(1),
        };
        game.step([Input::default(); 2]);
        feedback.advance(&game, 0);
        let aged = feedback.terminal;
        for _ in 0..120 {
            feedback.advance(&game, 0);
            assert_eq!(feedback.terminal, aged);
        }
        feedback.confirm(&events, 1);
        assert_eq!(feedback.terminal, aged);
        for _ in 1..6 {
            game.step([Input::default(); 2]);
            feedback.advance(&game, 0);
        }
        feedback.confirm(&events, 1);
        assert!(feedback.terminal.is_none());
        game.round = 2;
        game.phase = Phase::Intro(75);
        game.step([Input::default(); 2]);
        feedback.advance(&game, 0);
        feedback.confirm(&[Event::Knockout { match_end: true }], 2);
        assert!(feedback.terminal.is_none());
    }

    #[test]
    fn only_real_contacts_supply_a_terminal_marker_and_throw_uses_release_coordinates() {
        let mut feedback = Feedback::default();
        feedback.confirm(
            &[
                Event::ThrowTech {
                    x: 100.0,
                    direction: 1.0,
                },
                Event::Knockout { match_end: false },
            ],
            1,
        );
        assert!(feedback.terminal.is_none());
        let mut feedback = Feedback::default();
        feedback.confirm(
            &[
                contact(Move::Light, 100.0, 1.0),
                Event::ThrowRelease {
                    attacker: 1,
                    x: 970.0,
                    y: 8.0,
                    direction: -1.0,
                },
                Event::Knockout { match_end: true },
            ],
            1,
        );
        assert_eq!(
            feedback.terminal.unwrap().contact,
            Contact {
                x: 970.0,
                y: 8.0,
                direction: -1.0,
                kind: Move::Throw
            }
        );
    }

    #[test]
    fn spend_echo_uses_snapshot_attack_ticks_and_never_mutates_simulation() {
        for kind in [Move::Solar, Move::SolarClub] {
            let mut game = Match::new();
            game.phase = Phase::Fighting;
            game.fighters[0].energy = 100.0;
            let mut inputs = [Input::default(); 2];
            inputs[0].special = kind == Move::Solar;
            inputs[0].special2 = kind == Move::SolarClub;
            game.step(inputs);
            let baseline = Snapshot::capture(&game);
            let echo = meter_echo(&game.fighters[0]).unwrap();
            assert!((echo.0 - (100.0 - kind.meter_cost()) / 100.0).abs() < 0.002);
            assert_eq!(echo.1, 1.0);
            assert_eq!(Snapshot::capture(&game), baseline);
            game.hitstop = 5;
            for _ in 0..5 {
                game.step([Input::default(); 2]);
                assert_eq!(meter_echo(&game.fighters[0]), Some(echo));
            }
            let fighter = &mut game.fighters[0];
            for tick in 0..=11 {
                fighter.attack = Some(Attack {
                    id: creator_fighter::AttackId::from_move(kind, HitLevel::Mid),
                    kind,
                    tick,
                    connected: false,
                    confirmed_at: None,
                    level: HitLevel::Mid,
                });
                assert_eq!(meter_echo(fighter).is_some(), tick <= 10);
            }
            let mut insufficient = Match::new();
            insufficient.phase = Phase::Fighting;
            insufficient.fighters[0].energy = kind.meter_cost() - 0.1;
            insufficient.step(inputs);
            assert!(meter_echo(&insufficient.fighters[0]).is_none());
        }
        for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -10.0, 0.55] {
            assert_eq!(bounded_emphasis(invalid), 1.0);
        }
        assert_eq!(bounded_emphasis(2.0), 1.35);
    }

    #[test]
    fn damage_chips_accumulate_confirmed_losses_without_restart_or_fake_healing() {
        let mut feedback = Feedback::default();
        let mut game = Match::new();
        feedback.confirm_health(1, [MAX_HP; 2]);
        feedback.confirm_health(1, [900, 850]);
        assert_eq!(feedback.health_hp(0, MAX_HP), 900);
        assert_eq!(feedback.health_chip(0, 900), Some((0.9, 1.0)));
        for _ in 0..6 {
            game.step([Input::default(); 2]);
            feedback.advance(&game, 0);
            feedback.confirm_health(1, [900, 850]);
            assert_eq!(feedback.health_chip(0, 900), Some((0.9, 1.0)));
        }
        game.step([Input::default(); 2]);
        feedback.advance(&game, 0);
        let trail = feedback.health_chip(0, 900).unwrap().1;
        assert!(trail < 1.0);
        for _ in 0..100 {
            feedback.advance(&game, 0);
        }
        assert_eq!(
            feedback.health_chip(0, 900).unwrap().1,
            trail,
            "stalled tick must not drain"
        );
        feedback.confirm_health(1, [800, 750]);
        assert_eq!(
            feedback.health_chip(0, 800).unwrap().1,
            trail,
            "new loss cannot move the trail backward"
        );
        assert!(
            feedback.health_chip(0, MAX_HP).is_none(),
            "chip cannot cover an increased usable fill"
        );
        assert_eq!(
            feedback.health_chip(0, 700).unwrap().0,
            0.8,
            "speculative extra loss does not create confirmed damage"
        );
        for _ in 0..25 {
            game.step([Input::default(); 2]);
            feedback.advance(&game, 0);
        }
        assert!(feedback.health_chip(0, 800).is_none());
        assert!(feedback.health_chip(1, 750).is_none());
        feedback.confirm_health(2, [MAX_HP; 2]);
        assert!(feedback.health_chip(0, MAX_HP).is_none());
        assert_eq!(feedback.health_hp(1, 0), MAX_HP);
    }

    #[test]
    fn damage_feedback_is_read_only_and_spend_candidate_is_only_snapshot_math() {
        let mut feedback = Feedback::default();
        let mut game = Match::new();
        game.phase = Phase::Fighting;
        game.fighters[1].x = game.fighters[0].x + 60.0;
        feedback.confirm_health(game.round, [MAX_HP; 2]);
        let mut baseline = game.clone();
        for tick in 0..50 {
            let inputs = [
                Input {
                    light: tick == 0,
                    ..Input::default()
                },
                Input::default(),
            ];
            let previous_hitstop = game.hitstop;
            game.step(inputs);
            baseline.step(inputs);
            feedback.advance(&game, previous_hitstop);
            feedback.confirm_health(game.round, game.fighters.each_ref().map(|f| f.hp));
            assert_eq!(Snapshot::capture(&game), Snapshot::capture(&baseline));
        }
        for kind in [Move::Solar, Move::SolarClub] {
            for tick in [0, 1, 2, 5, 10, 11] {
                let fighter = &mut game.fighters[0];
                fighter.energy = 20.0;
                fighter.attack = Some(Attack {
                    id: creator_fighter::AttackId::from_move(kind, HitLevel::Mid),
                    kind,
                    tick,
                    connected: false,
                    confirmed_at: None,
                    level: HitLevel::Mid,
                });
                let before = fighter.clone();
                let current = meter_echo_treatment(fighter, false);
                let candidate = meter_echo_treatment(fighter, true);
                if tick <= 10 {
                    assert_eq!(current, Some((0.65, false)));
                    let (opacity, boundary) = candidate.unwrap();
                    assert!(boundary && (0.65..=0.95).contains(&opacity));
                    assert!(
                        (opacity
                            - if tick <= 2 {
                                0.95
                            } else if tick == 10 {
                                0.65
                            } else {
                                0.8375
                            })
                        .abs()
                            < 0.00001
                    );
                } else {
                    assert!(current.is_none() && candidate.is_none());
                }
                assert_eq!(*fighter, before);
            }
        }
    }
}
