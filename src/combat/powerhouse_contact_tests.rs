use super::*;

const CLIPS: &[&str] = &[
    "idle",
    "walk_forward",
    "walk_backward",
    "crouch",
    "jump",
    "stand_punch",
    "follow_punch",
    "low_punch",
    "forward_punch",
    "air_punch",
    "kick",
    "low_kick",
    "forward_kick",
    "air_kick",
    "heavy_impact",
    "low_heavy",
    "air_heavy",
    "solar_impact",
    "solar_club_impact",
    "hit",
    "hit_heavy",
    "hit_launch",
    "block",
    "crouch_block",
    "knockdown",
    "get_up",
    "throw_attacker",
    "throw_victim",
    "throw_over_attacker",
    "throw_over_victim",
    "taunt",
    "win",
    "intro",
];

#[test]
fn every_powerhouse_pose_has_own_finite_body_geometry_and_mirrors_without_a_striker_fallback() {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("powerhouse_collision.json")).unwrap();
    assert_ne!(
        data["draft"],
        serde_json::Value::Bool(true),
        "Final character geometry must replace the development draft"
    );
    for &clip in CLIPS {
        assert_eq!(
            data["clips"][clip].as_array().expect(clip).len(),
            4,
            "{clip}"
        );
        for frame in 0..4 {
            let mut right = Fighter::new(500.0, 1.0);
            right.character = CharacterId::Powerhouse;
            let mut left = right.clone();
            left.facing = -1.0;
            let r = right.hurtboxes_for_pose(clip, frame);
            let l = left.hurtboxes_for_pose(clip, frame);
            assert!(!r.is_empty());
            assert_eq!(r.len(), l.len());
            for (a, b) in r.iter().zip(l) {
                assert!(
                    a.x.is_finite() && a.y.is_finite() && a.w > 0.0 && a.h > 0.0,
                    "{clip}/{frame}"
                );
                assert!((a.x + b.x + a.w - 1000.0).abs() < 0.001);
                assert_eq!((a.y, a.w, a.h), (b.y, b.w, b.h));
            }
            if let Some(a) = right.hitbox_for_pose(clip, frame) {
                let b = left.hitbox_for_pose(clip, frame).unwrap();
                assert!((a.x + b.x + a.w - 1000.0).abs() < 0.001);
            }
        }
    }
}

fn command(id: AttackId, facing: f32) -> Input {
    Input {
        light: id.family() == MoveFamily::Punch,
        kick: id.family() == MoveFamily::Kick,
        heavy: id.family() == MoveFamily::Heavy,
        special2: id == AttackId::SolarClub,
        down: id.spec().stance == AttackStance::Low,
        left: matches!(id, AttackId::ForwardPunch | AttackId::ForwardKick) && facing < 0.0,
        right: matches!(id, AttackId::ForwardPunch | AttackId::ForwardKick) && facing > 0.0,
        ..Input::default()
    }
}

fn contact_fixture(
    id: AttackId,
    player: usize,
    facing: f32,
    placement: usize,
    victim: CharacterId,
    separation: f32,
    guard: bool,
) -> Option<(i32, u16)> {
    let mut chars = [victim; 2];
    chars[player] = CharacterId::Powerhouse;
    let mut game = Match::with_fighters(MatchRules::default(), chars);
    game.phase = Phase::Fighting;
    let left = match placement {
        0 => ARENA_LEFT,
        1 => 400.0,
        _ => ARENA_RIGHT - separation,
    };
    game.fighters[player].x = if facing > 0.0 {
        left
    } else {
        left + separation
    };
    game.fighters[1 - player].x = if facing > 0.0 {
        left + separation
    } else {
        left
    };
    game.fighters[player].facing = facing;
    game.fighters[1 - player].facing = -facing;
    if id.spec().stance == AttackStance::Air {
        game.fighters[player].y = match id {
            AttackId::AirPunch => 40.0,
            AttackId::AirKick => 60.0,
            _ => 90.0,
        };
        game.fighters[player].vy = -1.0;
    }
    let mut first = None;
    let mut hits = 0;
    for tick in 0..100 {
        let mut inputs = [Input::default(); 2];
        if tick == 0 {
            inputs[player] = command(id, facing);
        }
        inputs[1 - player].guard = guard;
        inputs[1 - player].down = guard && id.spec().stance == AttackStance::Low;
        game.step(inputs);
        for event in &game.events {
            if let Event::Hit {
                attacker,
                attack_id,
                blocked,
                damage,
                ..
            } = *event
            {
                if attacker == player && attack_id == id {
                    assert_eq!(blocked, guard);
                    first.get_or_insert((
                        damage,
                        game.fighters[player].attack.map_or(0, |attack| attack.tick),
                    ));
                    hits += 1;
                }
            }
        }
    }
    assert!(hits <= 1, "One active window must not hit repeatedly");
    first
}

#[test]
fn every_normal_and_headbutt_can_land_using_real_edges_in_both_slots_facings_and_at_walls() {
    for id in [
        AttackId::StandPunch,
        AttackId::LowPunch,
        AttackId::ForwardPunch,
        AttackId::AirPunch,
        AttackId::StandKick,
        AttackId::LowKick,
        AttackId::ForwardKick,
        AttackId::AirKick,
        AttackId::Heavy,
        AttackId::LowHeavy,
        AttackId::AirHeavy,
        AttackId::SolarClub,
    ] {
        for player in 0..2 {
            for facing in [-1.0, 1.0] {
                for placement in 0..3 {
                    for victim in [CharacterId::Striker, CharacterId::Powerhouse] {
                        for guard in [false, true] {
                            let contact = (48..=200).step_by(8).find_map(|separation| {
                                contact_fixture(
                                    id,
                                    player,
                                    facing,
                                    placement,
                                    victim,
                                    separation as f32,
                                    guard,
                                )
                            });
                            let (damage, tick) = contact.unwrap_or_else(|| panic!("No real contact: {id:?},slot{player},facing{facing},placement{placement},victim{victim:?},guard{guard}"));
                            assert_eq!(damage, if guard { 0 } else { id.spec().damage });
                            assert!(
                                tick > id.spec().startup
                                    && tick <= id.spec().startup + id.spec().active
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn thrown_dumbbells_hit_or_guard_once_and_carry_exact_owner_events() {
    for player in 0..2 {
        for facing in [-1.0, 1.0] {
            for victim in [CharacterId::Striker, CharacterId::Powerhouse] {
                for guard in [false, true] {
                    let mut chars = [victim; 2];
                    chars[player] = CharacterId::Powerhouse;
                    let mut game = Match::with_fighters(MatchRules::default(), chars);
                    game.phase = Phase::Fighting;
                    game.fighters[player].x = 500.0;
                    game.fighters[player].facing = facing;
                    game.fighters[1 - player].x = 500.0 + 150.0 * facing;
                    game.fighters[1 - player].facing = -facing;
                    let mut hits = 0;
                    let mut throws = 0;
                    for tick in 0..90 {
                        let mut inputs = [Input::default(); 2];
                        inputs[player].special = tick == 0;
                        inputs[1 - player].guard = guard;
                        game.step(inputs);
                        assert!(!game.events.contains(&Event::Shot));
                        for event in &game.events {
                            match *event {
                                Event::DumbbellThrown { player: owner } => {
                                    assert_eq!(owner, player);
                                    throws += 1;
                                }
                                Event::Hit {
                                    attacker,
                                    attack_id: AttackId::Solar,
                                    blocked,
                                    ..
                                } if attacker == player => {
                                    assert_eq!(blocked, guard);
                                    hits += 1;
                                }
                                _ => {}
                            }
                        }
                    }
                    assert_eq!(throws, 1);
                    assert_eq!(hits, 1);
                    assert_eq!(
                        game.fighters[1 - player].hp,
                        MAX_HP - if guard { 18 } else { 180 }
                    );
                    assert!(game.projectiles.is_empty());
                    assert!(!game.fighters[player].dumbbell_out);
                }
            }
        }
    }
}

#[test]
fn powerhouse_interruption_removes_the_flying_equipment_on_the_contact_frame_and_fay_shots_persist()
{
    for player in 0..2 {
        for character in [CharacterId::Striker, CharacterId::Powerhouse] {
            let mut characters = [CharacterId::Striker; 2];
            characters[player] = character;
            let mut game = Match::with_fighters(MatchRules::default(), characters);
            game.phase = Phase::Fighting;
            game.fighters[player].x = 200.0;
            game.fighters[player].facing = 1.0;
            game.fighters[1 - player].x = 850.0;
            game.fighters[1 - player].facing = -1.0;
            for tick in 0..=Move::Solar.startup() {
                let mut inputs = [Input::default(); 2];
                inputs[player].special = tick == 0;
                game.step(inputs);
            }
            assert_eq!(game.projectiles.len(), 1);
            let body = game.fighters[player].hurtboxes()[0];
            game.projectiles.push(Projectile {
                owner: 1 - player,
                x: body.x + body.w * 0.5 + 5.4,
                y: body.y + body.h * 0.5,
                direction: -1.0,
                life: 1,
            });
            game.step([Input::default(); 2]);
            assert!(game.fighters[player].stun > 0);
            assert!(game.fighters[player].attack.is_none());
            assert_eq!(
                game.projectiles
                    .iter()
                    .filter(|projectile| projectile.owner == player)
                    .count(),
                usize::from(character == CharacterId::Striker)
            );
            assert!(!game.fighters[player].dumbbell_out);
            assert!(game.fighters[player].energy < 50.0);
            assert!(game.hitstop > 0);
        }
    }
}

#[test]
fn powerhouse_headbutt_startup_can_be_interrupted_without_refunding_its_committed_cost() {
    for player in 0..2 {
        for facing in [-1.0, 1.0] {
            let mut characters = [CharacterId::Striker; 2];
            characters[player] = CharacterId::Powerhouse;
            let mut game = Match::with_fighters(MatchRules::default(), characters);
            game.phase = Phase::Fighting;
            game.fighters[player].x = 500.0;
            game.fighters[player].facing = facing;
            game.fighters[1 - player].x = 500.0 + 48.0 * facing;
            game.fighters[1 - player].facing = -facing;
            let mut starts = 0;
            let mut headbutt_hits = 0;
            for tick in 0..45 {
                let mut inputs = [Input::default(); 2];
                inputs[player].special2 = tick == 0;
                inputs[1 - player].light = tick == 0;
                game.step(inputs);
                starts += game.events.iter().filter(|event| matches!(event, Event::AttackStarted { player: owner, id: AttackId::SolarClub } if *owner == player)).count();
                headbutt_hits += game.events.iter().filter(|event| matches!(event, Event::Hit { attacker, attack_id: AttackId::SolarClub, .. } if *attacker == player)).count();
            }
            assert_eq!((starts, headbutt_hits), (1, 0));
            assert!(game.fighters[player].hp < MAX_HP);
            assert_eq!(game.fighters[1 - player].hp, MAX_HP);
            assert!(game.fighters[player].energy < 25.0);
        }
    }
}

#[test]
fn capture_and_fresh_tech_dispose_powerhouse_flying_equipment_without_discarding_fay_shots() {
    for capturer in [CharacterId::Striker, CharacterId::Powerhouse] {
        for victim in [CharacterId::Striker, CharacterId::Powerhouse] {
            for player in 0..2 {
                for facing in [-1.0, 1.0] {
                    for tech in [false, true] {
                        let mut characters = [victim; 2];
                        characters[player] = capturer;
                        let mut game = Match::with_fighters(MatchRules::default(), characters);
                        game.phase = Phase::Fighting;
                        game.fighters[player].x = 500.0;
                        game.fighters[player].facing = facing;
                        game.fighters[1 - player].x = 500.0 + 48.0 * facing;
                        game.fighters[1 - player].facing = -facing;
                        game.fighters[1 - player].attack = Some(Attack {
                            id: AttackId::Solar,
                            kind: Move::Solar,
                            tick: 34,
                            connected: false,
                            confirmed_at: None,
                            level: HitLevel::Mid,
                        });
                        game.projectiles.push(Projectile {
                            owner: 1 - player,
                            x: 500.0 - 100.0 * facing,
                            y: 114.0,
                            direction: -facing,
                            life: 23,
                        });
                        for tick in 0..=Move::Throw.startup() {
                            let mut inputs = [Input::default(); 2];
                            inputs[player].throw = tick == 0;
                            inputs[1 - player].throw = tech && tick == Move::Throw.startup();
                            game.step(inputs);
                        }
                        assert_eq!(game.grapple.is_some(), !tech);
                        assert_eq!(
                            game.projectiles.len(),
                            usize::from(victim == CharacterId::Striker)
                        );
                        assert!(!game.fighters[1 - player].dumbbell_out);
                        assert!(game.events.iter().any(|event| if tech {
                            matches!(event, Event::ThrowTech { .. })
                        } else {
                            matches!(event, Event::ThrowCapture { .. })
                        }));
                        assert!(game.fighters.iter().all(|fighter| fighter.hp == MAX_HP));
                    }
                }
            }
        }
    }
}
