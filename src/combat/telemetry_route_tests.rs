use super::*;
use crate::{AttackId, Input, MatchRules, MoveFamily, MAX_HP};

fn command(id: AttackId) -> Input {
    Input {
        light: id.family() == MoveFamily::Punch,
        kick: id.family() == MoveFamily::Kick,
        heavy: id.family() == MoveFamily::Heavy,
        special: id == AttackId::Solar,
        special2: id == AttackId::SolarClub,
        ..Input::default()
    }
}

fn route(ids: &[AttackId], meter: f32) -> (Match, RoundTelemetry) {
    let mut game = Match::with_rules(MatchRules::default());
    game.phase = Phase::Fighting;
    game.fighters[0].x = 400.0;
    game.fighters[1].x = 448.0;
    game.fighters[0].energy = meter;
    let mut telemetry = RoundTelemetry::default();
    let mut next = 0;
    let mut pending = true;
    let mut confirmed = false;
    for _ in 0..240 {
        let mut inputs = [Input::default(); 2];
        inputs[1].guard = confirmed;
        if pending && next < ids.len() {
            inputs[0] = command(ids[next]);
            next += 1;
            pending = false;
        }
        let before = game.clone();
        game.step(inputs);
        telemetry.observe(&before, &game).unwrap();
        for event in &game.events {
            if matches!(
                event,
                Event::Hit {
                    attacker: 0,
                    blocked: false,
                    ..
                }
            ) {
                pending = true;
                confirmed = true;
            }
        }
    }
    (game, telemetry)
}

#[test]
fn route_economics_include_startup_spending_retained_gain_and_stun_end() {
    use AttackId::*;
    for (ids, damage) in [
        (vec![StandPunch, StandKick, Heavy], 227),
        (vec![StandPunch, FollowPunch, StandKick, Heavy], 233),
        (vec![StandPunch, StandKick, Heavy, SolarClub], 359),
        (
            vec![StandPunch, FollowPunch, StandKick, Heavy, SolarClub],
            343,
        ),
    ] {
        let (game, telemetry) = route(&ids, 100.0);
        assert_eq!(MAX_HP - game.fighters[1].hp, damage);
        let metrics = &telemetry.current.as_ref().unwrap().routes[0];
        assert_eq!(metrics.starting_meter, 100.0);
        assert!(metrics.meter_observed_from_start);
        assert_eq!(
            metrics.meter_spent,
            if ids.contains(&SolarClub) { 80.0 } else { 0.0 }
        );
        assert!(
            (f64::from(metrics.starting_meter) - metrics.meter_spent + metrics.meter_gained
                - f64::from(metrics.ending_meter))
            .abs()
                < 0.0001
        );
        assert!(metrics.first_defender_actionable_tick.is_some());
        let interval = telemetry.latest_interval(0).unwrap();
        assert_eq!(interval.kind, IntervalKind::TrueCombo);
        assert_eq!(interval.actionable_ticks, 0);
        assert_eq!(interval.guard_recovery_ticks, 0);
    }
}

#[test]
fn extra_jab_affords_a_low_meter_ender_while_shortcut_does_not() {
    use AttackId::*;
    for (meter, ender) in [(28.0, Solar), (48.0, SolarClub)] {
        let (_, shortcut) = route(&[StandPunch, StandKick, Heavy, ender], meter);
        let (_, follow) = route(&[StandPunch, FollowPunch, StandKick, Heavy, ender], meter);
        assert_eq!(
            shortcut.current.as_ref().unwrap().players[0].meter_spent,
            0.0
        );
        assert_eq!(
            follow.current.as_ref().unwrap().players[0].meter_spent,
            f64::from(ender.spec().meter_cost)
        );
        assert_eq!(follow.current.as_ref().unwrap().routes[0].contacts.len(), 5);
    }
}

#[test]
fn legal_skip_reports_recovered_guard_and_opener_is_not_labeled_true() {
    use AttackId::*;
    let (_, telemetry) = route(&[StandPunch], 100.0);
    assert!(telemetry.latest_interval(0).is_none());
    let (game, telemetry) = route(&[StandPunch, Heavy], 100.0);
    assert_eq!(MAX_HP - game.fighters[1].hp, 45);
    let interval = telemetry.latest_interval(0).unwrap();
    assert_eq!(interval.kind, IntervalKind::PressureReset);
    assert!(interval.blocked);
    assert!(interval.actionable_ticks + interval.guard_recovery_ticks > 0);
}

#[test]
fn recovery_tick_guard_is_measured_even_before_independent_attack_actionability() {
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    let mut observer = AttackIntervals::default();
    let contact = Event::Hit {
        attacker: 0,
        attack_id: AttackId::StandPunch,
        damage: 45,
        combo_hit: 1,
        x: 0.0,
        y: 0.0,
        blocked: false,
        kind: super::super::Move::Light,
        direction: 1.0,
    };
    let mut after = game.clone();
    after.tick += 1;
    after.fighters[1].stun = 1;
    observer.observe(&game, &after, &[contact]);
    let before = after.clone();
    after.tick += 1;
    after.fighters[1].stun = 9;
    observer.observe(
        &before,
        &after,
        &[Event::Hit {
            attacker: 0,
            attack_id: AttackId::StandPunch,
            damage: 0,
            combo_hit: 0,
            x: 0.0,
            y: 0.0,
            blocked: true,
            kind: super::super::Move::Light,
            direction: 1.0,
        }],
    );
    let interval = observer.latest[0].as_ref().unwrap();
    assert_eq!(interval.actionable_ticks, 0);
    assert_eq!(interval.guard_recovery_ticks, 1);
    assert_eq!(interval.kind, IntervalKind::PressureReset);
    after.round += 1;
    observer.observe(&after, &after, &[]);
    assert!(observer.latest[0].is_none());
}

#[test]
fn mid_attack_attachment_does_not_claim_to_know_route_start_meter() {
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    game.fighters[0].x = 400.0;
    game.fighters[1].x = 448.0;
    game.step([command(AttackId::StandPunch), Input::default()]);
    let mut metrics = RoundTelemetry::default();
    for _ in 0..90 {
        let before = game.clone();
        game.step([Input::default(); 2]);
        metrics.observe(&before, &game).unwrap();
    }
    assert!(!metrics.current.as_ref().unwrap().routes[0].meter_observed_from_start);
}

#[test]
fn delayed_projectile_keeps_its_meter_origin_across_an_unrelated_melee_whiff() {
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    game.fighters[0].x = 56.0;
    game.fighters[1].x = 940.0;
    let mut metrics = RoundTelemetry::default();
    for tick in 0..260 {
        let before = game.clone();
        game.step([
            Input {
                special: tick == 0,
                light: tick == 70,
                ..Input::default()
            },
            Input::default(),
        ]);
        metrics.observe(&before, &game).unwrap();
    }
    let round = metrics.current.as_ref().unwrap();
    let solar = round
        .routes
        .iter()
        .find(|route| route.starter == "Solar")
        .unwrap();
    assert_eq!(round.players[0].meter_spent, 60.0);
    assert!(solar.meter_observed_from_start);
    assert_eq!(solar.starting_meter, 100.0);
    assert_eq!(solar.meter_spent, 60.0);
    assert!(
        (100.0 - solar.meter_spent + solar.meter_gained - f64::from(solar.ending_meter)).abs()
            < 0.0001
    );
}

#[test]
fn an_attack_started_during_one_route_keeps_its_origin_when_it_opens_a_fresh_route() {
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    game.fighters[0].x = 400.0;
    game.fighters[1].x = 448.0;
    let mut metrics = RoundTelemetry::default();
    let mut heavy = false;
    for tick in 0..180 {
        let before = game.clone();
        game.step([
            Input {
                light: tick == 0,
                heavy,
                ..Input::default()
            },
            Input::default(),
        ]);
        metrics.observe(&before, &game).unwrap();
        heavy = game.events.iter().any(|event| {
            matches!(
                event,
                Event::Hit {
                    attack_id: AttackId::StandPunch,
                    ..
                }
            )
        });
    }
    let routes = &metrics.current.as_ref().unwrap().routes;
    assert_eq!(routes.len(), 2);
    assert_eq!(routes[1].starter, "Heavy");
    assert!(routes[1].meter_observed_from_start);
    assert_eq!(routes[1].starting_meter, 100.0);
}

#[test]
fn ambiguous_projectile_origins_are_unknown_and_expire_before_a_fresh_shot() {
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    game.fighters[0].x = 56.0;
    game.fighters[1].x = 940.0;
    let mut metrics = RoundTelemetry::default();
    for tick in 0..550 {
        let special = [0, 70, 300].contains(&tick);
        if special {
            game.fighters[0].energy = 100.0;
        }
        let before = game.clone();
        game.step([
            Input {
                special,
                ..Input::default()
            },
            Input::default(),
        ]);
        metrics.observe(&before, &game).unwrap();
    }
    let routes = &metrics.current.as_ref().unwrap().routes;
    assert_eq!(routes.len(), 3);
    assert!(routes.iter().all(|route| route.starter == "Solar"));
    assert!(!routes[0].meter_observed_from_start);
    assert!(!routes[1].meter_observed_from_start);
    assert!(routes[2].meter_observed_from_start);
    assert_eq!(routes[2].starting_meter, 100.0);
    assert_eq!(routes[2].meter_spent, 60.0);
}

#[test]
fn missing_observations_invalidate_live_readouts_instead_of_leaving_a_stale_true_combo() {
    let (mut game, mut metrics) = route(&[AttackId::StandPunch, AttackId::StandKick], 100.0);
    assert_eq!(
        metrics.latest_interval(0).unwrap().kind,
        IntervalKind::TrueCombo
    );
    game.step([Input::default(); 2]);
    let before = game.clone();
    game.step([Input::default(); 2]);
    assert!(metrics.observe(&before, &game).is_err());
    assert!(metrics.latest_interval(0).is_none());
    assert!(metrics.latest_route(0).is_none());
    assert!(metrics.observation_error.is_some());
}
