use super::*;

#[test]
fn contact_origin_uses_incoming_body_surface_without_changing_overlap() {
    for facing in [-1.0, 1.0] {
        let mut victim = Fighter::new(500.0, facing);
        victim.y = 32.0;
        let hurt = victim.hurtbox();
        let probe = Box2 {
            x: hurt.x - 20.0,
            y: hurt.y - 20.0,
            w: hurt.w + 40.0,
            h: hurt.h + 40.0,
        };
        let regions = victim.hurtboxes();
        let largest = regions
            .iter()
            .max_by(|a, b| (a.w * a.h).total_cmp(&(b.w * b.h)))
            .unwrap();
        for incoming in [-1.0, 1.0] {
            let before = victim.clone();
            let point = victim.contact_point(probe, incoming).unwrap();
            assert_eq!(
                point.0,
                if incoming > 0.0 {
                    largest.x
                } else {
                    largest.x + largest.w
                }
            );
            assert_eq!(point.1, largest.y + largest.h * 0.5);
            assert!(victim.overlaps_hurtboxes(probe));
            assert_eq!(victim, before);
        }
        let miss = Box2 {
            x: 900.0,
            y: 300.0,
            w: 4.0,
            h: 4.0,
        };
        assert!(victim.contact_point(miss, facing).is_none());
        assert!(!victim.overlaps_hurtboxes(miss));
    }
}

#[test]
fn actual_strikes_and_projectiles_emit_on_the_victims_incoming_surface() {
    for owner in 0..2 {
        for direction in [-1.0, 1.0] {
            for kind in [
                Move::Light,
                Move::Kick,
                Move::Heavy,
                Move::Solar,
                Move::SolarClub,
            ] {
                for blocked in [false, true] {
                    let mut game = Match::new();
                    game.phase = Phase::Fighting;
                    game.fighters[owner].x = 500.0;
                    game.fighters[1 - owner].x = 500.0 + direction * 80.0;
                    let mut command = Input::default();
                    match kind {
                        Move::Light => command.light = true,
                        Move::Kick => command.kick = true,
                        Move::Heavy => command.heavy = true,
                        Move::Solar => command.special = true,
                        Move::SolarClub => command.special2 = true,
                        Move::Throw => unreachable!(),
                    }
                    let mut hit = false;
                    for tick in 0..90 {
                        let before = game.fighters[1 - owner].hurtboxes();
                        let mut inputs = [Input::default(); 2];
                        inputs[1 - owner].guard = blocked;
                        if tick == 0 {
                            inputs[owner] = command;
                        }
                        game.step(inputs);
                        if let Some(Event::Hit {
                            x, y, direction: d, ..
                        }) = game
                            .events
                            .iter()
                            .find(|e| matches!(e, Event::Hit { kind: k, .. } if *k == kind))
                        {
                            assert_eq!(*d, direction);
                            assert!(
                                before.iter().any(|b| {
                                    let edge = if direction > 0.0 { b.x } else { b.x + b.w };
                                    (*x - edge).abs() < 0.001
                                        && *y >= b.y - 2.0
                                        && *y <= b.y + b.h + 2.0
                                }),
                                "{owner}/{direction:?}/{kind:?}/{blocked}: {x}/{y}"
                            );
                            hit = true;
                            break;
                        }
                    }
                    assert!(hit, "missing {kind:?} contact");
                }
            }
        }
    }
}
