use super::*;

fn fighter() -> Fighter {
    Fighter::new(300.0, 1.0)
}

fn ready() -> Match {
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    game.fighters[0].x = 280.0;
    game.fighters[1].x = 350.0;
    game
}

#[test]
fn collision_ledger_covers_every_simulation_pose_frame() {
    let counts: std::collections::BTreeMap<String, usize> =
        serde_json::from_str(include_str!("pose_frame_counts.json")).unwrap();
    let profiles: serde_json::Value =
        serde_json::from_str(include_str!("collision_profiles.json")).unwrap();
    let clips = profiles["clips"].as_object().unwrap();
    assert_eq!(clips.len(), counts.len());
    let f = fighter();
    let mut frames = 0;
    for (name, &count) in &counts {
        assert_eq!(clips[name].as_array().unwrap().len(), count, "{name}");
        for frame in 0..count {
            let boxes = f.hurtboxes_for_pose(name, frame);
            assert!(boxes.len() >= 5, "{name}/{frame}");
            for b in boxes {
                assert!(b.w > 0.0 && b.h > 0.0);
                assert!(b.x >= f.x - 192.0 && b.x + b.w <= f.x + 192.0);
                assert!(b.y >= 0.0 && b.y + b.h <= 232.0);
            }
            frames += 1;
        }
    }
    assert_eq!(frames, 130);
}

#[test]
fn every_pose_and_contact_box_mirrors_about_the_feet() {
    let profiles: serde_json::Value =
        serde_json::from_str(include_str!("collision_profiles.json")).unwrap();
    let right = fighter();
    let mut left = right.clone();
    left.facing = -1.0;
    for (clip, frames) in profiles["clips"].as_object().unwrap() {
        for frame in 0..frames.as_array().unwrap().len() {
            for (r, l) in right
                .hurtboxes_for_pose(clip, frame)
                .iter()
                .zip(left.hurtboxes_for_pose(clip, frame))
            {
                assert_eq!(r.x - right.x, right.x - l.x - l.w, "{clip}/{frame}");
                assert_eq!((r.y, r.w, r.h), (l.y, l.w, l.h));
            }
        }
    }
    for kind in [Move::Light, Move::Heavy, Move::Kick, Move::SolarClub] {
        let mut r = right.clone();
        r.attack = Some(Attack {
            id: super::AttackId::from_move(kind, HitLevel::Mid),
            kind,
            tick: kind.startup() + 1,
            connected: false,
            confirmed_at: None,
            level: HitLevel::Mid,
        });
        let mut l = r.clone();
        l.facing = -1.0;
        let (r, l) = (r.hitbox().unwrap(), l.hitbox().unwrap());
        assert_eq!(r.x - right.x, right.x - l.x - l.w);
        assert_eq!((r.y, r.w, r.h), (l.y, l.w, l.h));
    }
}

#[test]
fn projectile_does_not_hit_empty_space_inside_the_hurtbox_union() {
    let mut game = ready();
    game.fighters[1].facing = 1.0;
    let x = game.fighters[1].x - 45.0;
    let empty = Box2 {
        x: x - 12.0,
        y: 150.0,
        w: 24.0,
        h: 20.0,
    };
    assert!(game.fighters[1].hurtbox().overlaps(empty));
    assert!(!game.fighters[1].overlaps_hurtboxes(empty));
    game.projectiles.push(Projectile {
        owner: 0,
        x: x - 6.4,
        y: 160.0,
        direction: 1.0,
        life: 10,
    });
    // Keep the target's pose facing away while checking the projectile contact.
    game.fighters[1].taunt = 1;
    game.fighters[1].attack = Some(Attack {
        id: super::AttackId::from_move(Move::Light, HitLevel::Mid),
        kind: Move::Light,
        tick: 20,
        connected: true,
        confirmed_at: None,
        level: HitLevel::Mid,
    });
    game.step([Input::default(); 2]);
    assert_eq!(game.fighters[1].hp, MAX_HP);
    assert_eq!(game.projectiles.len(), 1);
}

#[test]
fn body_tracks_crouch_height_tucked_jump_legs_and_get_up() {
    let mut f = fighter();
    let high = Box2 {
        x: f.x + 12.0,
        y: 155.0,
        w: 8.0,
        h: 8.0,
    };
    assert!(f.overlaps_hurtboxes(high));
    f.crouching = true;
    f.animation_tick = 10;
    assert!(!f.overlaps_hurtboxes(high));
    f.crouching = false;
    f.y = 80.0;
    f.vy = 0.0;
    let feet = Box2 {
        x: f.x - 10.0,
        y: 85.0,
        w: 30.0,
        h: 20.0,
    };
    assert!(!f.overlaps_hurtboxes(feet));
    let knees = Box2 { y: 135.0, ..feet };
    assert!(f.overlaps_hurtboxes(knees));
    f.y = 0.0;
    f.knockdown = 18;
    assert!(!f.overlaps_hurtboxes(high));
    f.knockdown = 1;
    assert!(f.overlaps_hurtboxes(high));
}

#[test]
fn weapons_and_solar_glow_are_not_body_hurtboxes() {
    let f = fighter();
    for (clip, frame, x, y) in [
        ("idle", 0, -60.0, 120.0),
        ("club_light", 0, 100.0, 120.0),
        ("solar_club", 0, 115.0, 116.0),
        ("knockdown", 3, 20.0, 16.0),
    ] {
        let point = Box2 {
            x: f.x + x,
            y,
            w: 2.0,
            h: 2.0,
        };
        assert!(
            !f.hurtboxes_for_pose(clip, frame)
                .iter()
                .any(|b| b.overlaps(point)),
            "{clip}"
        );
    }
}

#[test]
fn attack_contact_stays_on_the_visible_frame_and_stops_in_recovery() {
    let mut f = fighter();
    for (kind, level, y, clip) in [
        (Move::Light, HitLevel::Mid, 0.0, "stand_punch"),
        (Move::Heavy, HitLevel::Mid, 0.0, "heavy_impact"),
        (Move::Kick, HitLevel::Mid, 0.0, "kick"),
        (Move::Kick, HitLevel::Low, 0.0, "low_kick"),
        (Move::Kick, HitLevel::Overhead, 50.0, "air_kick"),
        (Move::SolarClub, HitLevel::Mid, 0.0, "solar_club_impact"),
    ] {
        f.y = y;
        f.attack = Some(Attack {
            id: super::AttackId::from_move(kind, level),
            kind,
            tick: kind.startup() + kind.active(),
            connected: false,
            confirmed_at: None,
            level,
        });
        let contact = match kind {
            Move::Heavy => 3,
            Move::Light | Move::SolarClub => 1,
            _ => 0,
        };
        assert_eq!(
            fighter_pose(&f, Phase::Fighting, false, 999),
            (clip, contact)
        );
        assert!(f.hitbox().is_some());
        f.attack.as_mut().unwrap().tick += 1;
        let follow = match kind {
            Move::Heavy => 4,
            Move::Light | Move::SolarClub => 2,
            _ => 1,
        };
        assert_eq!(
            fighter_pose(&f, Phase::Fighting, false, 999),
            (clip, follow)
        );
        assert!(f.hitbox().is_none());
    }
}

#[test]
fn hits_miss_beyond_the_visible_weapon_and_feet() {
    for input in [
        Input {
            light: true,
            ..Input::default()
        },
        Input {
            heavy: true,
            ..Input::default()
        },
        Input {
            kick: true,
            ..Input::default()
        },
        Input {
            kick: true,
            down: true,
            ..Input::default()
        },
        Input {
            special2: true,
            down: true,
            ..Input::default()
        },
    ] {
        let mut game = ready();
        game.fighters[1].x = 470.0;
        game.step([input, Input::default()]);
        assert_eq!(game.fighters[1].hp, MAX_HP);
        assert_eq!(game.combos[0].hits, 0);
    }
}

#[test]
fn get_up_immunity_prevents_projectile_and_normal_reentry() {
    let mut game = ready();
    game.fighters[1].knockdown = 10;
    game.fighters[1].stun = 10;
    game.projectiles.push(Projectile {
        owner: 0,
        x: 350.0,
        y: 75.0,
        direction: 1.0,
        life: 10,
    });
    game.step([
        Input {
            heavy: true,
            ..Input::default()
        },
        Input::default(),
    ]);
    assert_eq!(game.fighters[1].hp, MAX_HP);
    assert_eq!(game.fighters[1].knockdown, 9);
}

#[test]
fn scaling_limits_four_hit_damage_and_chip_cannot_finish_a_round() {
    assert_eq!(
        Move::Light.combo_damage(1)
            + Move::Kick.combo_damage(2)
            + Move::Heavy.combo_damage(3)
            + Move::SolarClub.combo_damage(4),
        359
    );
    assert!(Move::Light.combo_damage(100) >= 1);
    let mut game = ready();
    game.fighters[1].hp = 1;
    game.fighters[1].input.right = true;
    game.resolve_hit(0, Move::Solar, HitLevel::Mid, 280.0);
    assert_eq!(game.fighters[1].hp, 1);
    assert_eq!(game.combos[0].hits, 0);
    assert_eq!(game.phase, Phase::Fighting);
}

#[test]
fn grounded_solar_club_is_mid_and_energy_blocks_repeat_finishers() {
    let mut game = ready();
    game.step([
        Input {
            special2: true,
            down: true,
            ..Input::default()
        },
        Input::default(),
    ]);
    assert_eq!(game.fighters[0].attack.unwrap().level, HitLevel::Mid);
    for _ in 0..80 {
        game.step([Input::default(); 2]);
    }
    game.step([
        Input {
            special2: true,
            ..Input::default()
        },
        Input::default(),
    ]);
    assert!(game.fighters[0].attack.is_none());
    assert!(game.fighters[0].energy < 80.0);
}
