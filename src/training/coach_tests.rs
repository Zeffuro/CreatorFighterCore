use super::*;
use crate::training::{DummyBehavior, Training};
use creator_fighter::combat::telemetry::{IntervalKind, RoundTelemetry};
use creator_fighter::{AttackStance, MatchRules, MoveFamily, MAX_HP};

fn game(characters: [CharacterId; 2]) -> Match {
    let mut game = Match::with_fighters(
        MatchRules {
            round_seconds: 0,
            ..MatchRules::default()
        },
        characters,
    );
    game.phase = Phase::Fighting;
    game.fighters[0].x = 400.0;
    game.fighters[1].x = 448.0;
    game.fighters[0].facing = 1.0;
    game.fighters[1].facing = -1.0;
    game
}

fn command(id: AttackId) -> Input {
    Input {
        light: id.family() == MoveFamily::Punch,
        kick: id.family() == MoveFamily::Kick,
        heavy: id.family() == MoveFamily::Heavy,
        special: id == AttackId::Solar,
        special2: id == AttackId::SolarClub,
        down: id.spec().stance == AttackStance::Low,
        right: matches!(id, AttackId::ForwardPunch | AttackId::ForwardKick),
        ..Input::default()
    }
}

fn step(coach: &mut Coach, game: &mut Match, input: Input, dummy: Input, route: usize) -> Match {
    game.fighters[1].hp = MAX_HP;
    let before = game.clone();
    game.step([input, dummy]);
    let untouched = game.clone();
    coach.observe(&before, game, input, route);
    assert_eq!(*game, untouched, "coaching may not mutate simulation");
    before
}

#[test]
fn every_selected_route_matches_actual_contacts_for_both_kits_and_matchups() {
    let mut completed = 0;
    let mut failed = 0;
    let mut coverage = [(0, 0); 17];
    for attacker in [CharacterId::Striker, CharacterId::Powerhouse] {
        for defender in [CharacterId::Striker, CharacterId::Powerhouse] {
            for behavior in [DummyBehavior::AfterFirstHit, DummyBehavior::Stand] {
                for (index, route) in ROUTES.iter().enumerate() {
                    let ids = route.attack_ids();
                    let mut coach = Coach::default();
                    let mut game = game([attacker, defender]);
                    let mut training = Training::default();
                    training.settings.behavior = behavior;
                    let mut telemetry = RoundTelemetry::default();
                    let mut next = 0;
                    let mut send = true;
                    let mut contacts = Vec::new();
                    let mut all_true = true;
                    for _ in 0..260 {
                        let input = if send && next < ids.len() {
                            send = false;
                            let id = ids[next];
                            next += 1;
                            command(id)
                        } else {
                            Input::default()
                        };
                        let dummy = training.dummy_input(&game);
                        let before = step(&mut coach, &mut game, input, dummy, index);
                        telemetry.observe(&before, &game).unwrap();
                        for event in &game.events {
                            if let Event::Hit {
                                attacker: 0,
                                attack_id,
                                blocked,
                                ..
                            } = *event
                            {
                                contacts.push(attack_id);
                                all_true &= !blocked;
                                if contacts.len() > 1 {
                                    all_true &= telemetry.latest_interval(0).unwrap().kind
                                        == IntervalKind::TrueCombo;
                                }
                                send = true;
                            }
                        }
                        training.after_step(&mut game);
                    }
                    let expected = contacts == ids && all_true && !route.is_reset();
                    assert_eq!(
                        coach.status == CoachStatus::CompletedTrue,
                        expected,
                        "{attacker:?}/{defender:?}/{behavior:?}/{index}: {coach:?}, {contacts:?}"
                    );
                    if expected {
                        completed += 1;
                        coverage[index].0 += 1;
                    } else {
                        failed += 1;
                        coverage[index].1 += 1;
                    }
                    assert!(coach.history.len() <= 8);
                }
            }
        }
    }
    assert!(
        completed >= 80,
        "most close routes should demonstrate real completion"
    );
    assert!(failed >= 16, "reset routes must remain honestly incomplete");
    for (index, (completed, incomplete)) in coverage.into_iter().enumerate() {
        eprintln!(
            "coach route {index:02}: {completed} completed, {incomplete} honestly incomplete"
        );
    }
}

#[test]
fn wrong_direction_and_wrong_selected_route_never_certify() {
    for (selected, id) in [
        (0, AttackId::ForwardPunch),
        (6, AttackId::StandPunch),
        (10, AttackId::FollowPunch),
    ] {
        let mut game = game([CharacterId::Striker; 2]);
        let mut coach = Coach::default();
        for tick in 0..100 {
            step(
                &mut coach,
                &mut game,
                if tick == 0 {
                    command(id)
                } else {
                    Input::default()
                },
                Input::default(),
                selected,
            );
        }
        assert_eq!(coach.status, CoachStatus::Failed);
        assert_eq!(coach.reason, Some(CoachReason::WrongMove));
        assert_eq!(coach.matched, 0);
    }
}

#[test]
fn whiffs_and_blocked_openers_are_actual_outcomes() {
    for (distance, guard, reason) in [
        (300.0, false, CoachReason::Whiff),
        (48.0, true, CoachReason::Blocked),
    ] {
        let mut game = game([CharacterId::Powerhouse; 2]);
        game.fighters[1].x = game.fighters[0].x + distance;
        let mut coach = Coach::default();
        for tick in 0..100 {
            step(
                &mut coach,
                &mut game,
                if tick == 0 {
                    command(AttackId::StandPunch)
                } else {
                    Input::default()
                },
                Input {
                    guard,
                    ..Input::default()
                },
                0,
            );
        }
        assert_eq!(coach.reason, Some(reason));
        assert_eq!(coach.matched, 0);
        assert_eq!(coach.status, CoachStatus::Failed);
    }
}

#[test]
fn meter_failure_waits_for_buffer_expiry_and_history_distinguishes_presses() {
    let mut game = game([CharacterId::Striker; 2]);
    game.fighters[0].energy = 0.0;
    let mut coach = Coach::default();
    for tick in 0..6 {
        step(
            &mut coach,
            &mut game,
            if tick == 0 {
                command(AttackId::SolarClub)
            } else {
                Input::default()
            },
            Input::default(),
            3,
        );
        if tick < 5 {
            assert_eq!(coach.reason, None);
        }
    }
    assert_eq!(coach.reason, Some(CoachReason::InsufficientMeter));
    assert_eq!(coach.history.len(), 1);
    assert!(coach.history[0].started.is_none());
    assert!(coach.history[0].input.special2);
    assert_eq!(coach.history[0].tick, 1);
}

#[test]
fn early_follow_buffer_and_hitstop_do_not_become_premature_failures() {
    let mut game = game([CharacterId::Striker; 2]);
    let mut coach = Coach::default();
    step(
        &mut coach,
        &mut game,
        command(AttackId::StandPunch),
        Input::default(),
        0,
    );
    step(&mut coach, &mut game, Input::default(), Input::default(), 0);
    step(
        &mut coach,
        &mut game,
        command(AttackId::StandPunch),
        Input::default(),
        0,
    );
    for _ in 0..3 {
        step(&mut coach, &mut game, Input::default(), Input::default(), 0);
        assert_eq!(coach.reason, None);
    }
    let frozen = game.hitstop;
    assert!(frozen > 0);
    for _ in 0..frozen {
        step(&mut coach, &mut game, Input::default(), Input::default(), 0);
        assert_eq!(coach.reason, None, "hitstop cannot expire buffered input");
    }
    for _ in 0..80 {
        step(&mut coach, &mut game, Input::default(), Input::default(), 0);
    }
    assert_ne!(coach.status, CoachStatus::CompletedTrue);
    assert!(matches!(
        coach.reason,
        Some(CoachReason::MissingConfirm | CoachReason::MissingFollow)
    ));
    assert!(!coach
        .history
        .iter()
        .any(|entry| entry.started == Some(AttackId::FollowPunch)));
}

#[test]
fn route_change_and_reset_ignore_inflight_contacts_and_hp_healing() {
    let mut game = game([CharacterId::Striker; 2]);
    let mut coach = Coach::default();
    step(
        &mut coach,
        &mut game,
        command(AttackId::StandPunch),
        Input::default(),
        0,
    );
    for _ in 0..70 {
        step(&mut coach, &mut game, Input::default(), Input::default(), 5);
    }
    assert_eq!(coach.matched, 0);
    assert_eq!(coach.status, CoachStatus::Ready);
    assert!(coach.history.is_empty());
    coach.reset();
    assert_eq!(coach.status, CoachStatus::Ready);
    assert_eq!(coach.reason, None);
    assert_eq!(coach.matched, 0);
}

#[test]
fn route_metadata_preserves_follow_forward_and_family_recommendations() {
    assert_eq!(ROUTES.len(), 17);
    assert_eq!(ROUTES[0].attack_ids()[1], AttackId::FollowPunch);
    assert_eq!(ROUTES[10].attack_ids()[0], AttackId::ForwardPunch);
    assert_eq!(ROUTES[11].attack_ids()[0], AttackId::ForwardKick);
    for (index, route) in ROUTES.iter().enumerate() {
        assert_eq!(route.situational(), matches!(index, 10 | 11));
        assert_eq!(route.is_reset(), matches!(index, 12 | 13));
    }
    for family in super::super::routes::RouteFamily::ALL {
        assert_eq!(ROUTES[family.recommended_route()].family(), family);
    }
}

#[test]
fn powerhouse_equipment_rejection_and_interruption_use_observed_state() {
    let mut flying = game([CharacterId::Powerhouse; 2]);
    flying.fighters[1].x = 800.0;
    flying.step([command(AttackId::Solar), Input::default()]);
    while !flying.fighters[0].dumbbell_out {
        flying.step([Input::default(); 2]);
        assert!(flying.tick < 40);
    }
    let mut coach = Coach::default();
    for tick in 0..6 {
        step(
            &mut coach,
            &mut flying,
            if tick == 0 {
                command(AttackId::Solar)
            } else {
                Input::default()
            },
            Input::default(),
            2,
        );
    }
    assert_eq!(coach.reason, Some(CoachReason::EquipmentUnavailable));
    assert!(coach.history.iter().all(|entry| entry.started.is_none()));

    let mut interrupted = game([CharacterId::Striker; 2]);
    let mut coach = Coach::default();
    for tick in 0..30 {
        step(
            &mut coach,
            &mut interrupted,
            if tick == 0 {
                command(AttackId::Heavy)
            } else {
                Input::default()
            },
            if tick == 1 {
                command(AttackId::StandPunch)
            } else {
                Input::default()
            },
            3,
        );
    }
    assert_eq!(coach.reason, Some(CoachReason::Interrupted));
    assert_eq!(coach.status, CoachStatus::Failed);
    assert_eq!(coach.matched, 0);
}

#[test]
fn no_fresh_follow_and_late_kick_have_honest_failure_hints() {
    for (route, reason) in [(0, CoachReason::MissingFollow), (5, CoachReason::Gap)] {
        let mut game = game([CharacterId::Powerhouse; 2]);
        let mut coach = Coach::default();
        for tick in 0..100 {
            let input = if tick == 0 {
                command(AttackId::StandPunch)
            } else if tick == 70 {
                command(AttackId::StandKick)
            } else {
                Input::default()
            };
            step(&mut coach, &mut game, input, Input::default(), route);
        }
        assert_eq!(coach.reason, Some(reason));
        assert_eq!(coach.status, CoachStatus::Failed);
        assert_eq!(coach.matched, 1);
    }
}

#[test]
fn changing_route_does_not_certify_a_starter_from_an_old_buffer() {
    let mut game = game([CharacterId::Striker; 2]);
    let mut coach = Coach::default();
    step(
        &mut coach,
        &mut game,
        command(AttackId::Heavy),
        Input::default(),
        3,
    );
    while game.fighters[0]
        .attack
        .is_some_and(|attack| attack.tick < Move::Heavy.total() - 3)
    {
        step(&mut coach, &mut game, Input::default(), Input::default(), 3);
    }
    step(
        &mut coach,
        &mut game,
        command(AttackId::StandPunch),
        Input::default(),
        3,
    );
    for _ in 0..90 {
        step(&mut coach, &mut game, Input::default(), Input::default(), 5);
    }
    assert_eq!(coach.matched, 0);
    assert_eq!(coach.status, CoachStatus::Ready);
    assert!(coach
        .history
        .iter()
        .any(|entry| entry.started == Some(AttackId::StandPunch)));
}

#[test]
fn a_fresh_corrected_follow_can_succeed_after_an_early_press_expires() {
    let mut game = game([CharacterId::Striker; 2]);
    let mut coach = Coach::default();
    let mut corrected = false;
    let mut kick = false;
    for tick in 0..160 {
        let input = if tick == 0 || tick == 2 {
            command(AttackId::StandPunch)
        } else if !corrected && coach.reason == Some(CoachReason::MissingConfirm) {
            corrected = true;
            command(AttackId::FollowPunch)
        } else if kick {
            kick = false;
            command(AttackId::StandKick)
        } else {
            Input::default()
        };
        step(&mut coach, &mut game, input, Input::default(), 0);
        kick |= game.events.iter().any(|event| {
            matches!(
                event,
                Event::Hit {
                    attacker: 0,
                    attack_id: AttackId::FollowPunch,
                    blocked: false,
                    ..
                }
            )
        });
    }
    assert!(corrected);
    assert_eq!(coach.matched, 3);
    assert_eq!(coach.status, CoachStatus::CompletedTrue);
    assert_eq!(coach.reason, None);
}

#[test]
fn selected_damage_resets_and_ignores_old_projectile_contacts() {
    let mut close = game([CharacterId::Striker; 2]);
    let mut coach = Coach::default();
    let mut actual_damage = 0;
    for tick in 0..12 {
        step(
            &mut coach,
            &mut close,
            if tick == 0 {
                command(AttackId::StandPunch)
            } else {
                Input::default()
            },
            Input::default(),
            0,
        );
        actual_damage += close
            .events
            .iter()
            .map(|event| match *event {
                Event::Hit {
                    attacker: 0,
                    damage,
                    blocked: false,
                    ..
                } => damage,
                _ => 0,
            })
            .sum::<i32>();
    }
    assert_eq!(coach.matched, 1);
    assert!(actual_damage > 0);
    assert_eq!(coach.damage, actual_damage);
    step(
        &mut coach,
        &mut close,
        Input::default(),
        Input::default(),
        5,
    );
    assert_eq!((coach.matched, coach.damage), (0, 0));
    assert!(close.combos[0].damage > 0);

    let mut flying = game([CharacterId::Striker; 2]);
    flying.fighters[1].x = 800.0;
    let mut coach = Coach::default();
    step(
        &mut coach,
        &mut flying,
        command(AttackId::Solar),
        Input::default(),
        4,
    );
    while flying.projectiles.is_empty() {
        step(
            &mut coach,
            &mut flying,
            Input::default(),
            Input::default(),
            4,
        );
        assert!(flying.tick < 30);
    }
    let mut old_projectile_hit = false;
    for _ in 0..130 {
        step(
            &mut coach,
            &mut flying,
            Input::default(),
            Input::default(),
            9,
        );
        old_projectile_hit |= flying.events.iter().any(|event| {
            matches!(
                event,
                Event::Hit {
                    attacker: 0,
                    attack_id: AttackId::Solar,
                    blocked: false,
                    ..
                }
            )
        });
    }
    assert!(old_projectile_hit);
    assert!(flying.combos[0].damage > 0);
    assert_eq!((coach.matched, coach.damage), (0, 0));
    assert_eq!(coach.status, CoachStatus::Ready);
    coach.reset();
    assert_eq!(coach.damage, 0);
}

#[test]
fn stun_guard_and_air_rejections_do_not_fabricate_meter_diagnoses() {
    for mode in ["stun", "guard", "air", "guard_then_release"] {
        let mut game = game([CharacterId::Striker; 2]);
        game.fighters[0].energy = 0.0;
        game.fighters[0].stun = if mode == "stun" { 20 } else { 0 };
        game.fighters[0].y = if mode == "air" { 100.0 } else { 0.0 };
        let mut coach = Coach::default();
        for tick in 0..6 {
            step(
                &mut coach,
                &mut game,
                Input {
                    special: tick == 0,
                    guard: mode == "guard" || (mode == "guard_then_release" && tick == 0),
                    ..Input::default()
                },
                Input::default(),
                2,
            );
            if tick < 5 {
                assert_eq!(coach.reason, None);
            }
        }
        assert_eq!(coach.reason, Some(CoachReason::MissingConfirm), "{mode}");
        assert_eq!((coach.matched, coach.damage), (0, 0));
        assert!(coach.history.iter().all(|entry| entry.started.is_none()));
    }
}
