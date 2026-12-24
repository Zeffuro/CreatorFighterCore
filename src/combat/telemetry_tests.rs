use super::{telemetry::*, *};

fn ready() -> Match {
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    game.fighters[0].x = 280.0;
    game.fighters[1].x = 350.0;
    game
}

fn step(game: &mut Match, metrics: &mut RoundTelemetry, inputs: [Input; 2]) {
    let before = game.clone();
    game.step(inputs);
    assert_eq!(metrics.observe(&before, game), Ok(true));
}

#[test]
fn counts_fighting_hitstop_and_lethal_tick_but_no_result_or_intro() {
    let mut game = ready();
    game.fighters[1].hp = 1;
    let mut metrics = RoundTelemetry::default();
    game.hitstop = 4;
    step(&mut game, &mut metrics, [Input::default(); 2]);
    for tick in 0..20 {
        step(
            &mut game,
            &mut metrics,
            [
                Input {
                    heavy: tick == 0,
                    ..Input::default()
                },
                Input::default(),
            ],
        );
        if !metrics.completed.is_empty() {
            break;
        }
    }
    let round = metrics.completed[0].clone();
    assert_eq!(round.end_reason.as_deref(), Some("ko"));
    assert_eq!(round.ordinary_hitstop_ticks, 4);
    assert_eq!(
        round.fighting_ticks,
        4 + u64::from(Move::Heavy.startup()) + 1
    );
    for _ in 0..30 {
        step(&mut game, &mut metrics, [Input::default(); 2]);
    }
    assert_eq!(metrics.completed, vec![round]);
    assert!(metrics.current.is_none());
}

#[test]
fn agency_distinguishes_forced_stun_block_and_chosen_commitment() {
    let mut game = ready();
    let mut metrics = RoundTelemetry::default();
    step(
        &mut game,
        &mut metrics,
        [
            Input {
                heavy: true,
                ..Input::default()
            },
            Input::default(),
        ],
    );
    for _ in 0..30 {
        step(&mut game, &mut metrics, [Input::default(); 2]);
    }
    let round = metrics.current.as_ref().unwrap();
    assert!(round.players[0].chosen_commitment_ticks > 0);
    assert!(round.players[1].victim_lockout_ticks > 0);
    assert_eq!(round.players[0].victim_lockout_ticks, 0);
    assert_eq!(round.players[1].block_lockout_ticks, 0);
    assert_eq!(round.players[0].actionable_ticks, 1);
    game.hitstop = 0;
    game.fighters[0].attack = None;
    game.fighters[0].landing = 6;
    assert!(independently_actionable(&game, 0));
}

#[test]
fn blocked_starter_has_no_damage_route_and_whiff_is_not_a_block() {
    let mut game = ready();
    let mut metrics = RoundTelemetry::default();
    for tick in 0..60 {
        step(
            &mut game,
            &mut metrics,
            [
                Input {
                    heavy: tick == 0,
                    ..Input::default()
                },
                Input {
                    guard: true,
                    ..Input::default()
                },
            ],
        );
    }
    let round = metrics.current.as_ref().unwrap();
    assert_eq!(round.players[0].blocked_starters, 1);
    assert_eq!(round.players[0].whiffs, 0);
    assert!(round.routes.is_empty());
    assert!(round.players[1].block_lockout_ticks > 0);
    game.fighters[1].x = 850.0;
    for tick in 0..60 {
        step(
            &mut game,
            &mut metrics,
            [
                Input {
                    heavy: tick == 0,
                    ..Input::default()
                },
                Input::default(),
            ],
        );
    }
    assert_eq!(metrics.current.as_ref().unwrap().players[0].whiffs, 1);
}

#[test]
fn meter_reports_actual_spend_and_retained_gain_including_same_tick_regen() {
    let mut game = ready();
    let mut metrics = RoundTelemetry::default();
    step(
        &mut game,
        &mut metrics,
        [
            Input {
                special: true,
                ..Input::default()
            },
            Input::default(),
        ],
    );
    let player = &metrics.current.as_ref().unwrap().players[0];
    assert_eq!(player.meter_spent, 60.0);
    assert_eq!(player.started_attacks.get("Solar"), Some(&1));
    assert_eq!(
        player.started_attacks.values().sum::<u64>(),
        player.attacks_started
    );
    assert_eq!(
        metrics.current.as_ref().unwrap().remaining_meter,
        game.fighters.each_ref().map(|f| f.energy)
    );
    assert!((player.meter_gained - 0.085).abs() < 0.00001);
    assert_eq!(
        metrics.current.as_ref().unwrap().players[1].meter_gained,
        0.0
    );
}

#[test]
fn same_tick_interruption_retains_committed_cost_without_inventing_a_whiff() {
    let mut game = ready();
    game.fighters[1].attack = Some(Attack {
        id: AttackId::Heavy,
        kind: Move::Heavy,
        tick: Move::Heavy.startup(),
        connected: false,
        confirmed_at: None,
        level: HitLevel::Mid,
    });
    let mut metrics = RoundTelemetry::default();
    step(
        &mut game,
        &mut metrics,
        [
            Input {
                special: true,
                ..Input::default()
            },
            Input::default(),
        ],
    );
    assert!(game.fighters[0].attack.is_none());
    let player = &metrics.current.as_ref().unwrap().players[0];
    assert_eq!(player.meter_spent, 60.0);
    assert_eq!(player.interrupted_attempts, 1);
    assert_eq!(player.whiffs, 0);
}

#[test]
fn midround_attach_is_explicitly_distinguished_from_observed_fighting_start() {
    let mut game = ready();
    game.tick = 80;
    let mut metrics = RoundTelemetry::default();
    step(&mut game, &mut metrics, [Input::default(); 2]);
    assert!(!metrics.current.unwrap().observed_from_start);
    game.phase = Phase::Intro(1);
    let mut metrics = RoundTelemetry::default();
    step(&mut game, &mut metrics, [Input::default(); 2]);
    step(&mut game, &mut metrics, [Input::default(); 2]);
    assert!(metrics.current.unwrap().observed_from_start);
}

#[test]
fn duplicate_confirmations_do_not_count_and_missing_steps_are_rejected() {
    let before = ready();
    let mut after = before.clone();
    after.step([Input::default(); 2]);
    let mut metrics = RoundTelemetry::default();
    assert_eq!(metrics.observe(&before, &after), Ok(true));
    assert_eq!(metrics.observe(&before, &after), Ok(false));
    let mut later = after.clone();
    later.step([Input::default(); 2]);
    let missing = later.clone();
    later.step([Input::default(); 2]);
    assert!(metrics.observe(&missing, &later).is_err());
    assert_eq!(metrics.current.unwrap().fighting_ticks, 1);
}

#[test]
fn observer_does_not_change_gameplay_and_routes_reset_only_after_neutral() {
    let mut observed = ready();
    let mut control = observed.clone();
    let mut metrics = RoundTelemetry::default();
    for tick in 0..150 {
        let inputs = [
            Input {
                heavy: tick == 0,
                ..Input::default()
            },
            Input::default(),
        ];
        control.step(inputs);
        step(&mut observed, &mut metrics, inputs);
        assert_eq!(observed, control);
    }
    let round = metrics.current.as_ref().unwrap();
    assert_eq!(round.meaningful_exchanges, 1);
    assert_eq!(round.routes.len(), 1);
    assert_eq!(round.routes[0].starter, "Heavy");
    assert_eq!(round.players[0].starter_damage["Heavy"], 135);
    assert_eq!(round.players[0].damage_dealt, 135);
    observed.fighters[1].x = observed.fighters[0].x + 70.0;
    for tick in 0..100 {
        step(
            &mut observed,
            &mut metrics,
            [
                Input {
                    heavy: tick == 0,
                    ..Input::default()
                },
                Input::default(),
            ],
        );
    }
    assert_eq!(metrics.current.as_ref().unwrap().meaningful_exchanges, 2);
    assert_eq!(metrics.current.as_ref().unwrap().routes.len(), 2);
}

#[test]
fn projectile_expiration_is_counted_after_launcher_recovery() {
    let mut game = ready();
    game.projectiles.push(Projectile {
        owner: 0,
        x: ARENA_LEFT - 94.0,
        y: 114.0,
        direction: -1.0,
        life: 30,
    });
    let mut metrics = RoundTelemetry::default();
    step(&mut game, &mut metrics, [Input::default(); 2]);
    let round = metrics.current.unwrap();
    assert_eq!(round.players[0].attacks_started, 0);
    assert_eq!(round.players[0].whiffs, 1);
}
