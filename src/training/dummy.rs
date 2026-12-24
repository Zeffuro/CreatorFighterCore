use super::{DummyBehavior, Training};
use creator_fighter::{Event, HitLevel, Input, Match, MAX_HP};

impl Training {
    pub fn dummy_input(&self, game: &Match) -> Input {
        if self.basics.is_some() {
            return Input::default();
        }
        let guard = match self.settings.behavior {
            DummyBehavior::AfterFirstHit => self.contacted,
            DummyBehavior::GuardAll => true,
            _ => false,
        };
        let low = game.fighters[0]
            .attack
            .is_some_and(|attack| attack.spec().hit_level == HitLevel::Low);
        Input {
            guard,
            down: (guard && low) || self.settings.behavior == DummyBehavior::Crouch,
            jump: self.settings.behavior == DummyBehavior::Jump,
            ..Input::default()
        }
    }

    pub fn before_step(&self, game: &mut Match) {
        if self.settings.invincible {
            game.fighters[1].hp = MAX_HP;
        }
    }

    // Observe the damaged state before restoring HP, especially for throw telemetry.
    pub fn after_step(&mut self, game: &mut Match) {
        self.contacted |= game.events.iter().any(|event| {
            matches!(
                event,
                Event::Hit {
                    attacker: 0,
                    blocked: false,
                    ..
                } | Event::ThrowRelease { attacker: 0, .. }
            )
        });
        if self.settings.invincible {
            game.fighters[1].hp = MAX_HP;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use creator_fighter::combat::telemetry::{IntervalKind, RoundTelemetry};
    use creator_fighter::{
        AttackId, AttackStance, CharacterId, MatchRules, Move, MoveFamily, Phase,
    };

    fn make_game(character: CharacterId) -> Match {
        let mut game = Match::with_fighters(
            MatchRules {
                round_seconds: 0,
                ..MatchRules::default()
            },
            [character; 2],
        );
        game.phase = Phase::Fighting;
        place(&mut game);
        game
    }

    fn place(game: &mut Match) {
        game.fighters[0].x = 400.0;
        game.fighters[0].facing = 1.0;
        game.fighters[0].energy = 100.0;
        game.fighters[1].x = 448.0;
        game.fighters[1].facing = -1.0;
    }

    fn command(id: AttackId) -> Input {
        Input {
            light: id.family() == MoveFamily::Punch,
            kick: id.family() == MoveFamily::Kick,
            heavy: id.family() == MoveFamily::Heavy,
            special: id == AttackId::Solar,
            special2: id == AttackId::SolarClub,
            throw: id == AttackId::Throw,
            down: id.spec().stance == AttackStance::Low,
            right: matches!(id, AttackId::ForwardPunch | AttackId::ForwardKick),
            ..Input::default()
        }
    }

    fn step(
        training: &mut Training,
        game: &mut Match,
        metrics: &mut RoundTelemetry,
        attack: Input,
    ) -> Vec<Event> {
        training.before_step(game);
        let before = game.clone();
        let dummy = training.dummy_input(game);
        game.step([attack, dummy]);
        metrics.observe(&before, game).unwrap();
        let events = game.events.clone();
        training.after_step(game);
        assert_eq!(game.phase, Phase::Fighting);
        assert_eq!(game.wins, [0; 2]);
        assert!(!events
            .iter()
            .any(|event| matches!(event, Event::RoundOver | Event::Knockout { .. })));
        if training.settings.invincible {
            assert_eq!(game.fighters[1].hp, MAX_HP);
        }
        events
    }

    fn damage(events: &[Event]) -> i64 {
        events
            .iter()
            .map(|event| match event {
                Event::Hit {
                    attacker: 0,
                    damage,
                    ..
                } => i64::from(*damage),
                Event::ThrowRelease { attacker: 0, .. } => i64::from(Move::Throw.damage()),
                _ => 0,
            })
            .sum()
    }

    fn ground_attempt(
        training: &mut Training,
        game: &mut Match,
        metrics: &mut RoundTelemetry,
        id: AttackId,
        gap: f32,
    ) -> i64 {
        place(game);
        game.fighters[1].x = game.fighters[0].x + gap;
        game.fighters[1].hp = 1;
        let mut actual = 0;
        for tick in 0..180 {
            let events = step(
                training,
                game,
                metrics,
                if tick == 0 {
                    command(id)
                } else {
                    Input::default()
                },
            );
            for event in &events {
                if let Event::Hit { attack_id, .. } = event {
                    assert_eq!(*attack_id, id);
                }
            }
            actual += damage(&events);
        }
        actual
    }

    #[test]
    fn defaults_reset_and_dummy_modes_do_not_use_hp_as_contact_history() {
        let mut training = Training::default();
        let mut game = make_game(CharacterId::Striker);
        assert!(training.settings.invincible);
        assert_eq!(training.settings.behavior, DummyBehavior::AfterFirstHit);
        game.fighters[1].hp = 1;
        assert!(!training.dummy_input(&game).guard);
        training.before_step(&mut game);
        assert_eq!(game.fighters[1].hp, MAX_HP);
        for behavior in DummyBehavior::ALL {
            training.settings.behavior = behavior;
            let input = training.dummy_input(&game);
            assert_eq!(input.guard, behavior == DummyBehavior::GuardAll);
            assert_eq!(input.down, behavior == DummyBehavior::Crouch);
            assert_eq!(input.jump, behavior == DummyBehavior::Jump);
        }
        training.selected_route = 7;
        training.settings.behavior = DummyBehavior::GuardAll;
        training.contacted = true;
        training.menu.select(super::super::Panel::Settings, 3);
        training.panel = Some(super::super::Panel::Settings);
        training.reset();
        assert!(!training.contacted);
        assert_eq!(training.selected_route, 7);
        assert_eq!(training.settings.behavior, DummyBehavior::GuardAll);
        assert_eq!(training.panel, None);
        assert_eq!(training.menu.cursor(super::super::Panel::Settings), 3);
    }

    #[test]
    fn guard_after_real_hit_survives_hp_restore_and_matches_low_height() {
        let mut training = Training::default();
        let mut game = make_game(CharacterId::Striker);
        let mut metrics = RoundTelemetry::default();
        let mut dealt = 0;
        for tick in 0..60 {
            let events = step(
                &mut training,
                &mut game,
                &mut metrics,
                if tick == 0 {
                    command(AttackId::LowPunch)
                } else {
                    Input::default()
                },
            );
            dealt += damage(&events);
        }
        assert_eq!(dealt, 45);
        assert!(training.dummy_input(&game).guard);
        assert_eq!(game.fighters[1].hp, MAX_HP);
        place(&mut game);
        step(
            &mut training,
            &mut game,
            &mut metrics,
            command(AttackId::LowKick),
        );
        assert!(training.dummy_input(&game).down);
        let mut blocked = false;
        for _ in 0..80 {
            blocked |= step(&mut training, &mut game, &mut metrics, Input::default())
                .iter()
                .any(|event| matches!(event, Event::Hit { blocked: true, .. }));
        }
        assert!(blocked);
        assert_eq!(metrics.current.unwrap().players[0].damage_dealt, 45);
    }

    #[test]
    fn throw_capture_does_not_enable_guard_until_actual_release_damage() {
        for character in [CharacterId::Striker, CharacterId::Powerhouse] {
            let mut training = Training::default();
            let mut game = make_game(character);
            let mut metrics = RoundTelemetry::default();
            let mut captured = false;
            let mut released = false;
            for tick in 0..120 {
                let events = step(
                    &mut training,
                    &mut game,
                    &mut metrics,
                    if tick == 0 {
                        command(AttackId::Throw)
                    } else {
                        Input::default()
                    },
                );
                captured |= events
                    .iter()
                    .any(|event| matches!(event, Event::ThrowCapture { .. }));
                released |= events
                    .iter()
                    .any(|event| matches!(event, Event::ThrowRelease { .. }));
                assert_eq!(training.dummy_input(&game).guard, released);
            }
            assert!(captured && released);
            assert_eq!(game.fighters[1].hp, MAX_HP);
            assert_eq!(metrics.current.unwrap().players[0].damage_dealt, 120);
        }
    }

    #[test]
    fn infinite_health_repeated_ground_projectile_and_throw_contacts_keep_real_damage() {
        use AttackId::*;
        for character in [CharacterId::Striker, CharacterId::Powerhouse] {
            let mut training = Training::default();
            training.settings.behavior = DummyBehavior::Stand;
            let mut game = make_game(character);
            let mut metrics = RoundTelemetry::default();
            let mut total = 0;
            for id in [
                StandPunch,
                LowPunch,
                ForwardPunch,
                StandKick,
                LowKick,
                ForwardKick,
                Heavy,
                LowHeavy,
                Solar,
                SolarClub,
                Throw,
            ] {
                let gap = [48.0, 60.0, 70.0, 80.0, 90.0, 100.0, 120.0]
                    .into_iter()
                    .find(|&gap| {
                        let mut candidate = make_game(character);
                        let mut candidate_metrics = RoundTelemetry::default();
                        ground_attempt(
                            &mut training,
                            &mut candidate,
                            &mut candidate_metrics,
                            id,
                            gap,
                        ) == i64::from(id.spec().damage)
                    })
                    .expect("the normal/special/throw has a reachable real contact");
                for _ in 0..12 {
                    let actual = ground_attempt(&mut training, &mut game, &mut metrics, id, gap);
                    assert_eq!(actual, i64::from(id.spec().damage), "{character:?}/{id:?}");
                    assert_eq!(game.combos[0].damage, id.spec().damage);
                    total += actual;
                }
            }
            assert!(total > i64::from(MAX_HP) * 10);
            assert_eq!(metrics.current.unwrap().players[0].damage_dealt, total);
            assert!(training.contacted);
            assert_eq!(game.round, 1);
        }
    }

    #[test]
    fn repeated_air_normals_use_real_jump_inputs_and_preserve_hit_damage() {
        for character in [CharacterId::Striker, CharacterId::Powerhouse] {
            for id in [AttackId::AirPunch, AttackId::AirKick, AttackId::AirHeavy] {
                let mut working_delay = None;
                for delay in 30..=56 {
                    let mut training = Training::default();
                    training.settings.behavior = DummyBehavior::Stand;
                    let mut game = make_game(character);
                    let mut metrics = RoundTelemetry::default();
                    let mut actual = 0;
                    for tick in 0..120 {
                        actual += damage(&step(
                            &mut training,
                            &mut game,
                            &mut metrics,
                            if tick == 0 {
                                Input {
                                    jump: true,
                                    ..Input::default()
                                }
                            } else if tick == delay {
                                command(id)
                            } else {
                                Input::default()
                            },
                        ));
                    }
                    if actual == i64::from(id.spec().damage) {
                        working_delay = Some(delay);
                        break;
                    }
                }
                let delay = working_delay.expect("a real descending jump-in must contact");
                let mut training = Training::default();
                training.settings.behavior = DummyBehavior::Stand;
                let mut game = make_game(character);
                let mut metrics = RoundTelemetry::default();
                for _ in 0..12 {
                    place(&mut game);
                    let mut actual = 0;
                    for tick in 0..120 {
                        actual += damage(&step(
                            &mut training,
                            &mut game,
                            &mut metrics,
                            if tick == 0 {
                                Input {
                                    jump: true,
                                    ..Input::default()
                                }
                            } else if tick == delay {
                                command(id)
                            } else {
                                Input::default()
                            },
                        ));
                    }
                    assert_eq!(actual, i64::from(id.spec().damage), "{character:?}/{id:?}");
                }
                assert_eq!(
                    metrics.current.unwrap().players[0].damage_dealt,
                    i64::from(id.spec().damage) * 12
                );
            }
        }
    }

    fn route(ids: &[AttackId]) -> (Match, RoundTelemetry) {
        let mut training = Training::default();
        let mut game = make_game(CharacterId::Striker);
        let mut metrics = RoundTelemetry::default();
        let mut next = 0;
        let mut pending = true;
        for _ in 0..240 {
            let input = if pending && next < ids.len() {
                pending = false;
                next += 1;
                command(ids[next - 1])
            } else {
                Input::default()
            };
            let events = step(&mut training, &mut game, &mut metrics, input);
            pending |= events.iter().any(|event| {
                matches!(
                    event,
                    Event::Hit {
                        attacker: 0,
                        blocked: false,
                        ..
                    }
                )
            });
        }
        (game, metrics)
    }

    #[test]
    fn hp_restoration_preserves_true_routes_and_does_not_hide_recovered_guard() {
        use AttackId::*;
        let (game, metrics) = route(&[StandPunch, FollowPunch, StandKick, Heavy, SolarClub]);
        assert_eq!(game.combos[0].hits, 5);
        assert_eq!(game.combos[0].damage, 343);
        assert_eq!(
            metrics.current.as_ref().unwrap().players[0].damage_dealt,
            343
        );
        assert_eq!(
            metrics.latest_interval(0).unwrap().kind,
            IntervalKind::TrueCombo
        );
        let (_, opener) = route(&[StandPunch]);
        assert!(opener.latest_interval(0).is_none());
        let (_, reset) = route(&[StandPunch, Heavy]);
        assert_eq!(reset.current.as_ref().unwrap().players[0].damage_dealt, 45);
        let interval = reset.latest_interval(0).unwrap();
        assert_eq!(interval.kind, IntervalKind::PressureReset);
        assert!(interval.blocked);
        assert!(interval.actionable_ticks + interval.guard_recovery_ticks > 0);
    }

    #[test]
    fn disabled_infinite_health_is_identical_to_an_ordinary_match() {
        let mut training = Training::default();
        training.settings.invincible = false;
        training.settings.behavior = DummyBehavior::Stand;
        let mut practice = make_game(CharacterId::Powerhouse);
        practice.fighters[1].hp = 1;
        let mut ordinary = practice.clone();
        for tick in 0..30 {
            let input = if tick == 0 {
                command(AttackId::StandPunch)
            } else {
                Input::default()
            };
            training.before_step(&mut practice);
            ordinary.step([input, Input::default()]);
            practice.step([input, training.dummy_input(&practice)]);
            training.after_step(&mut practice);
            assert_eq!(ordinary, practice);
        }
        assert!(matches!(ordinary.phase, Phase::RoundEnd { .. }));
        assert_eq!(ordinary.fighters[1].hp, 0);
    }

    #[test]
    fn reachable_one_step_damage_cannot_exhaust_a_refilled_dummy() {
        let projectile_life = ((creator_fighter::ARENA_RIGHT - creator_fighter::ARENA_LEFT + 192.0)
            / 5.4)
            .ceil() as u32;
        let max_projectiles = projectile_life.div_ceil(u32::from(Move::Solar.total()));
        assert_eq!(max_projectiles, 4);
        assert!(!AttackId::Solar.can_cancel_into(AttackId::Solar));
        assert!(!AttackId::Solar.can_cancel_into(AttackId::SolarClub));
        let max_damage = max_projectiles as i32 * Move::Solar.damage() + Move::SolarClub.damage();
        assert!(max_damage < MAX_HP);
        for character in [CharacterId::Striker, CharacterId::Powerhouse] {
            let mut training = Training::default();
            training.settings.behavior = DummyBehavior::Jump;
            let mut game = make_game(character);
            let mut metrics = RoundTelemetry::default();
            for tick in 0..2400 {
                game.fighters[0].energy = 100.0;
                let events = step(
                    &mut training,
                    &mut game,
                    &mut metrics,
                    Input {
                        special: tick % 300 < 240,
                        special2: tick % 300 >= 240,
                        ..Input::default()
                    },
                );
                assert!(damage(&events) < i64::from(MAX_HP));
                assert!(game.projectiles.len() <= max_projectiles as usize);
            }
        }
    }
}
