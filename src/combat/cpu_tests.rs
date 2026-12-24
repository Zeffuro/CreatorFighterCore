use super::*;

#[test]
fn recovery_punish_lands_before_guard_returns_at_the_heavy_startup_boundary() {
    for mirrored in [false, true] {
        for (remaining, expected) in [
            (Move::Heavy.startup() + 1, Move::Light),
            (Move::Heavy.startup() + 2, Move::Heavy),
        ] {
            let mut game = spacing(70.0, mirrored);
            game.tick = 1;
            game.fighters[0].attack = Some(Attack {
                id: super::AttackId::from_move(Move::Light, HitLevel::Mid),
                kind: Move::Light,
                tick: Move::Light.total() - remaining,
                connected: true,
                confirmed_at: None,
                level: HitLevel::Mid,
            });
            let punish = game.cpu_input_with_difficulty(Difficulty::Hard);
            assert_eq!(punish.heavy, expected == Move::Heavy);
            assert_eq!(punish.light, expected == Move::Light);
            for tick in 0..Move::Heavy.startup() + 2 {
                game.step([
                    Input {
                        guard: true,
                        ..Input::default()
                    },
                    if tick == 0 { punish } else { Input::default() },
                ]);
                if game.fighters[0].hp < MAX_HP {
                    break;
                }
            }
            assert_eq!(game.fighters[0].hp, MAX_HP - expected.damage());
        }
    }
}
use crate::replay::Snapshot;

fn spacing(distance: f32, mirrored: bool) -> Match {
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    game.tick = 20;
    game.fighters[0].x = 512.0 - distance * 0.5;
    game.fighters[1].x = 512.0 + distance * 0.5;
    if mirrored {
        game.fighters.swap(0, 1);
    }
    game
}

#[test]
fn defensive_spacing_does_not_flip_guard_and_approach_on_adjacent_ticks() {
    for mirrored in [false, true] {
        for distance in [
            154.0, 155.0, 156.0, 184.0, 185.0, 186.0, 204.0, 205.0, 206.0,
        ] {
            let mut game = spacing(distance, mirrored);
            let mut directions = Vec::new();
            let mut guards = Vec::new();
            for _ in 0..24 {
                let input = game.cpu_input_with_difficulty(Difficulty::Hard);
                directions.push(i32::from(input.right) - i32::from(input.left));
                game.step([Input::default(), input]);
                guards.push(game.fighters[1].guarding);
            }
            let reversals = directions
                .windows(2)
                .filter(|pair| pair[0] * pair[1] == -1)
                .count();
            let guard_flips = guards.windows(2).filter(|pair| pair[0] != pair[1]).count();
            assert!(reversals <= 1 && guard_flips <= 2,
                "distance={distance}, mirrored={mirrored}, reversals={reversals}, guard_flips={guard_flips}, directions={directions:?}");
        }
    }
}

#[test]
fn defensive_retreat_settles_but_tracks_a_genuinely_approaching_opponent() {
    for mirrored in [false, true] {
        let mut game = spacing(154.0, mirrored);
        for _ in 0..35 {
            game.step([
                Input::default(),
                game.cpu_input_with_difficulty(Difficulty::Hard),
            ]);
        }
        let gap = (game.fighters[1].x - game.fighters[0].x).abs();
        assert!((185.0..=189.0).contains(&gap), "gap={gap}");
        assert!(
            !game.cpu_input_with_difficulty(Difficulty::Hard).left
                && !game.cpu_input_with_difficulty(Difficulty::Hard).right
        );
        let before = game.fighters[1].x;
        for _ in 0..20 {
            game.step([
                Input::default(),
                game.cpu_input_with_difficulty(Difficulty::Hard),
            ]);
        }
        assert_eq!(game.fighters[1].x, before);
        let mut game = spacing(154.0, mirrored);
        let advance = Input {
            left: mirrored,
            right: !mirrored,
            ..Input::default()
        };
        for _ in 0..24 {
            game.step([advance, game.cpu_input_with_difficulty(Difficulty::Hard)]);
        }
        assert!(game.fighters[1].guarding);
        assert!(((game.fighters[1].x - game.fighters[0].x).abs() - 154.0).abs() < 4.0);
    }
}

#[test]
fn defensive_spacing_intent_survives_snapshots_and_keeps_attack_priority() {
    let mut game = spacing(154.0, false);
    for _ in 0..6 {
        game.step([
            Input::default(),
            game.cpu_input_with_difficulty(Difficulty::Hard),
        ]);
    }
    let mut restored = Snapshot::capture(&game).restore();
    for _ in 0..160 {
        assert_eq!(
            game.cpu_input_with_difficulty(Difficulty::Hard),
            restored.cpu_input_with_difficulty(Difficulty::Hard)
        );
        game.step([
            Input::default(),
            game.cpu_input_with_difficulty(Difficulty::Hard),
        ]);
        restored.step([
            Input::default(),
            restored.cpu_input_with_difficulty(Difficulty::Hard),
        ]);
        assert_eq!(Snapshot::capture(&game), Snapshot::capture(&restored));
    }
    let mut game = spacing(70.0, false);
    game.fighters[0].attack = Some(Attack {
        id: super::AttackId::from_move(Move::Light, HitLevel::Mid),
        kind: Move::Light,
        tick: 12,
        connected: true,
        confirmed_at: None,
        level: HitLevel::Mid,
    });
    assert!(game.cpu_input_with_difficulty(Difficulty::Hard).heavy);
}

fn projectile_fixture(cpu: CharacterId, foe: CharacterId, facing: f32, gap: f32) -> Match {
    let mut game = Match::with_fighters(MatchRules::default(), [foe, cpu]);
    game.phase = Phase::Fighting;
    game.fighters[1].x = if facing > 0.0 { 150.0 } else { 850.0 };
    game.fighters[0].x = game.fighters[1].x + facing * gap;
    game.fighters[1].facing = facing;
    game.fighters[0].facing = -facing;
    game
}

#[test]
fn cpu_dumbbell_approaches_out_of_range_but_keeps_reachable_shots_and_fay_range() {
    for cpu in [CharacterId::Striker, CharacterId::Powerhouse] {
        for foe in [CharacterId::Striker, CharacterId::Powerhouse] {
            for facing in [-1.0, 1.0] {
                for (difficulty, tick) in [
                    (Difficulty::Easy, 318),
                    (Difficulty::Normal, 318),
                    (Difficulty::Hard, 159),
                ] {
                    for gap in [240.0, 650.0] {
                        let mut game = projectile_fixture(cpu, foe, facing, gap);
                        game.tick = tick;
                        let command = game.cpu_input_with_difficulty(difficulty);
                        let reachable = cpu == CharacterId::Striker || gap == 240.0;
                        assert_eq!(command.special, reachable);
                        assert_eq!(command.right, facing > 0.0);
                        assert_eq!(command.left, facing < 0.0);
                        let mut hits = 0;
                        for age in 0..210 {
                            game.step([
                                Input::default(),
                                if age == 0 { command } else { Input::default() },
                            ]);
                            hits += game
                                .events
                                .iter()
                                .filter(|event| matches!(event, Event::Hit { attacker: 1, .. }))
                                .count();
                        }
                        assert_eq!(hits, usize::from(reachable));
                        assert_eq!(
                            game.fighters[0].hp,
                            MAX_HP - if reachable { 180 } else { 0 }
                        );
                        if !reachable {
                            assert_eq!(game.fighters[1].energy, MAX_METER);
                        }
                        assert!(game.projectiles.is_empty());
                    }
                }
            }
        }
    }
}

#[test]
fn cpu_dumbbell_reach_matches_the_real_final_expiry_contact_in_both_facings() {
    for player in 0..2 {
        for foe in [CharacterId::Striker, CharacterId::Powerhouse] {
            for facing in [-1.0, 1.0] {
                for clearance in [-0.125, 0.125] {
                    let mut game = projectile_fixture(CharacterId::Powerhouse, foe, facing, 300.0);
                    game.tick = 159;
                    let mut projectile = Projectile {
                        owner: 1,
                        x: game.fighters[1].x
                            + facing
                                * (Projectile::SPAWN_OFFSET
                                    + Projectile::SPEED * f32::from(Projectile::POWERHOUSE_LIFE)),
                        y: Projectile::HEIGHT,
                        direction: facing,
                        life: 1,
                    };
                    let last = projectile.hitbox();
                    let edge = if facing > 0.0 {
                        last.x + last.w
                    } else {
                        last.x
                    };
                    let near = game.fighters[0]
                        .hurtboxes()
                        .iter()
                        .filter(|hurt| hurt.y < last.y + last.h && hurt.y + hurt.h > last.y)
                        .map(|hurt| {
                            if facing > 0.0 {
                                hurt.x
                            } else {
                                -(hurt.x + hurt.w)
                            }
                        })
                        .fold(f32::INFINITY, f32::min)
                        * facing;
                    game.fighters[0].x += edge - near + facing * clearance;
                    assert_eq!(
                        game.cpu_input_with_difficulty(Difficulty::Hard).special,
                        clearance < 0.0
                    );
                    projectile.x -= facing * Projectile::SPEED;
                    if player == 0 {
                        game.fighters.swap(0, 1);
                        projectile.owner = 0;
                    }
                    game.projectiles.push(projectile);
                    game.step([Input::default(); 2]);
                    assert_eq!(
                        game.fighters[1 - player].hp,
                        MAX_HP - if clearance < 0.0 { 180 } else { 0 }
                    );
                    assert!(game.projectiles.is_empty());
                }
            }
        }
    }
}
