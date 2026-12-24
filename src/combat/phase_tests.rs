use super::*;

fn ready(attacker: usize, direction: f32) -> Match {
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    game.fighters[attacker].x = 512.0 - direction * 35.0;
    game.fighters[1 - attacker].x = 512.0 + direction * 35.0;
    game.fighters[attacker].facing = direction;
    game.fighters[1 - attacker].facing = -direction;
    game
}

fn input(kind: Move) -> Input {
    Input {
        light: kind == Move::Light,
        heavy: kind == Move::Heavy,
        kick: kind == Move::Kick,
        special: kind == Move::Solar,
        special2: kind == Move::SolarClub,
        ..Input::default()
    }
}

fn wait(game: &mut Match, ticks: u16, defender: usize) {
    let mut inputs = [Input::default(); 2];
    inputs[defender].guard = true;
    for _ in 0..ticks {
        game.step(inputs);
    }
}

#[test]
fn light_and_heavy_accept_immediately_but_only_contact_in_the_active_phase() {
    for attacker in [0, 1] {
        for direction in [-1.0, 1.0] {
            for kind in [Move::Light, Move::Heavy] {
                let mut game = ready(attacker, direction);
                let defender = 1 - attacker;
                let mut inputs = [Input::default(); 2];
                inputs[attacker] = input(kind);
                game.step(inputs);
                assert_eq!(
                    game.events,
                    [
                        Event::Swing(kind),
                        Event::AttackStarted {
                            player: attacker,
                            id: AttackId::from_move(kind, HitLevel::Mid)
                        }
                    ]
                );
                for tick in 1..=kind.startup() {
                    if tick > 1 {
                        game.step([Input::default(); 2]);
                    }
                    let f = &game.fighters[attacker];
                    let attack = f.attack.unwrap();
                    assert_eq!((attack.kind, attack.tick), (kind, tick));
                    assert_eq!(kind.phase(tick), AttackPhase::Startup);
                    assert_eq!(game.fighters[defender].hp, MAX_HP);
                    assert_eq!(attack.confirmed_at, None);
                    assert_eq!(game.hitstop, 0);
                    assert!(f.hitbox().is_none());
                    let (clip, frame) = fighter_pose(f, game.phase, attacker == 1, game.tick);
                    assert_eq!(
                        frame,
                        if kind == Move::Heavy {
                            if tick <= 4 {
                                0
                            } else if tick <= 10 {
                                1
                            } else {
                                2
                            }
                        } else {
                            0
                        }
                    );
                    assert_eq!(f.hurtboxes(), f.hurtboxes_for_pose(clip, frame));
                }
                game.step([Input::default(); 2]);
                let f = &game.fighters[attacker];
                assert_eq!(game.fighters[defender].hp, MAX_HP - kind.damage());
                assert_eq!(f.attack.unwrap().confirmed_at, Some(kind.startup() + 1));
                assert_eq!(kind.phase(f.attack.unwrap().tick), AttackPhase::Active);
                assert_eq!(
                    fighter_pose(f, game.phase, attacker == 1, game.tick).1,
                    if kind == Move::Heavy { 3 } else { 1 }
                );
                assert!(f.hitbox().is_some());
                assert_eq!(game.hitstop, kind.hitstop(false));
                let hp = game.fighters[defender].hp;
                let mut active_frames = 1;
                while game.fighters[attacker].attack.is_some() {
                    let frozen = game.hitstop > 0;
                    game.step([Input::default(); 2]);
                    if let Some(attack) = game.fighters[attacker].attack {
                        let f = &game.fighters[attacker];
                        let frame = fighter_pose(f, game.phase, attacker == 1, game.tick).1;
                        if kind.phase(attack.tick) == AttackPhase::Active {
                            active_frames += u16::from(!frozen);
                            assert_eq!(frame, if kind == Move::Heavy { 3 } else { 1 });
                        } else {
                            assert!((1..=5).contains(&frame));
                            assert!(f.hitbox().is_none());
                        }
                    }
                    assert_eq!(game.fighters[defender].hp, hp);
                }
                assert_eq!(active_frames, kind.active());
            }
        }
    }
}

#[test]
fn actual_late_contact_anchors_the_cancel_window_and_expiry() {
    for kind in [Move::Light, Move::Kick, Move::Heavy] {
        let next = if kind == Move::Light {
            Move::Kick
        } else {
            Move::Solar
        };
        for expired in [false, true] {
            let mut game = ready(0, 1.0);
            game.fighters[1].x = 850.0;
            game.step([input(kind), Input::default()]);
            let contact = kind.startup() + kind.active();
            while game.fighters[0].attack.unwrap().tick < contact - 1 {
                game.step([Input::default(); 2]);
            }
            game.fighters[1].x = game.fighters[0].x + 70.0;
            game.step([Input::default(); 2]);
            assert_eq!(game.fighters[0].attack.unwrap().confirmed_at, Some(contact));
            let delay = kind.cancel_window() + u16::from(expired);
            wait(&mut game, kind.hitstop(false) + delay, 1);
            game.step([
                input(next),
                Input {
                    guard: true,
                    ..Input::default()
                },
            ]);
            assert_eq!(
                game.fighters[0].attack.unwrap().kind,
                if expired { kind } else { next }
            );
        }
    }
}

#[test]
fn late_kick_to_heavy_stays_true_but_late_direct_light_to_heavy_has_a_guardable_gap() {
    for attacker in [0, 1] {
        for direction in [-1.0, 1.0] {
            for opener in [Move::Light, Move::Kick] {
                let mut game = ready(attacker, direction);
                let defender = 1 - attacker;
                let mut inputs = [Input::default(); 2];
                inputs[attacker] = input(opener);
                press_to_contact(&mut game, opener, inputs);
                wait(
                    &mut game,
                    opener.hitstop(false)
                        + if opener == Move::Kick {
                            9
                        } else {
                            opener.cancel_window()
                        },
                    defender,
                );
                inputs[attacker] = input(Move::Heavy);
                inputs[defender].guard = true;
                press_to_contact(&mut game, Move::Heavy, inputs);
                if opener == Move::Kick {
                    assert_eq!(game.combos[attacker].hits, 2);
                    assert_eq!(game.combos[attacker].damage, 90 + 121);
                    assert!(game.combos[attacker].active);
                    assert!(!game.fighters[defender].blockstun);
                } else {
                    assert_eq!(game.combos[attacker].hits, 1);
                    assert_eq!(game.combos[attacker].damage, 45);
                    assert!(!game.combos[attacker].active);
                    assert!(game.fighters[defender].blockstun);
                    assert_eq!(game.fighters[defender].hp, MAX_HP - 45);
                }
            }
        }
    }
}

#[test]
fn heavy_windup_can_be_interrupted_and_blocked_heavy_can_be_punished_by_heavy() {
    for attacker in [0, 1] {
        for direction in [-1.0, 1.0] {
            let defender = 1 - attacker;
            let mut game = ready(attacker, direction);
            let mut inputs = [Input::default(); 2];
            inputs[attacker] = input(Move::Heavy);
            inputs[defender] = input(Move::Light);
            press_to_contact(&mut game, Move::Light, inputs);
            assert_eq!(game.fighters[attacker].hp, MAX_HP - 45);
            assert_eq!(game.fighters[defender].hp, MAX_HP);
            assert!(game.fighters[attacker].attack.is_none());

            let mut game = ready(attacker, direction);
            inputs[defender] = Input {
                guard: true,
                ..Input::default()
            };
            press_to_contact(&mut game, Move::Heavy, inputs);
            assert!(game.fighters[defender].blockstun);
            let mut punished = false;
            for _ in 0..35 {
                let mut follow = [Input::default(); 2];
                follow[attacker] = Input {
                    guard: true,
                    ..Input::default()
                };
                follow[defender].heavy = game.fighters[defender].stun <= 5;
                game.step(follow);
                if game.fighters[attacker].hp < MAX_HP {
                    punished = true;
                    assert!(game.fighters[attacker].attack.is_none());
                    break;
                }
            }
            assert!(punished);
            assert_eq!(game.fighters[attacker].hp, MAX_HP - 135);
            assert_eq!(game.fighters[defender].hp, MAX_HP);
        }
    }
}

#[test]
fn faster_light_beats_a_simultaneous_kick_start_at_shared_reach() {
    for attacker in [0, 1] {
        for direction in [-1.0, 1.0] {
            let mut game = ready(attacker, direction);
            let mut inputs = [Input::default(); 2];
            inputs[attacker] = input(Move::Kick);
            inputs[1 - attacker] = input(Move::Light);
            press_to_contact(&mut game, Move::Light, inputs);
            assert_eq!(game.fighters[attacker].hp, MAX_HP - 45);
            assert_eq!(game.fighters[1 - attacker].hp, MAX_HP);
            assert!(game.fighters[attacker].attack.is_none());
        }
    }
}
