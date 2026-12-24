use super::*;
use crate::replay::Snapshot;

fn ready(owner: usize, facing: f32, distance: f32) -> Match {
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    game.fighters[owner].x = 512.0 - facing * distance;
    game.fighters[owner].facing = facing;
    game.fighters[1 - owner].x = 512.0;
    game.fighters[1 - owner].facing = -facing;
    game
}

#[test]
fn heavy_command_starts_anticipation_immediately_then_has_four_distinct_phases() {
    let mut game = ready(0, 1.0, 70.0);
    game.step([
        Input {
            heavy: true,
            ..Input::default()
        },
        Input::default(),
    ]);
    assert_eq!(game.fighters[0].attack.unwrap().tick, 1);
    assert_eq!(
        fighter_pose(&game.fighters[0], game.phase, false, 0),
        ("heavy_impact", 0)
    );
    assert_eq!(game.fighters[1].hp, MAX_HP);
    let mut fighter = game.fighters[0].clone();
    for (tick, phase, clip, frame) in [
        (1, AttackPhase::Startup, "heavy_impact", 0),
        (5, AttackPhase::Startup, "heavy_impact", 1),
        (11, AttackPhase::Startup, "heavy_impact", 2),
        (15, AttackPhase::Active, "heavy_impact", 3),
        (19, AttackPhase::FollowThrough, "heavy_impact", 4),
        (23, AttackPhase::FollowThrough, "heavy_impact", 5),
        (27, AttackPhase::Recovery, "heavy_impact", 5),
        (35, AttackPhase::Recovery, "club_heavy", 2),
        (43, AttackPhase::Recovery, "club_heavy", 3),
    ] {
        fighter.attack.as_mut().unwrap().tick = tick;
        assert_eq!(Move::Heavy.phase(tick), phase);
        assert_eq!(fighter_pose(&fighter, game.phase, false, 0), (clip, frame));
        assert_eq!(fighter.hitbox().is_some(), phase == AttackPhase::Active);
    }
    assert_eq!(
        Move::Heavy.startup()
            + Move::Heavy.active()
            + Move::Heavy.follow_through()
            + Move::Heavy.recovery(),
        Move::Heavy.total()
    );
}

#[test]
fn heavy_contact_has_readable_freeze_dedicated_reaction_and_grounded_weight_on_both_sides() {
    for owner in [0, 1] {
        for facing in [-1.0, 1.0] {
            let mut game = ready(owner, facing, 70.0);
            let target = 1 - owner;
            let mut input = [Input::default(); 2];
            input[owner].heavy = true;
            press_to_contact(&mut game, Move::Heavy, input);
            assert_eq!(game.fighters[target].hp, MAX_HP - Move::Heavy.damage());
            assert_eq!(game.hitstop, 11);
            assert_eq!(game.fighters[target].stun, 36);
            assert_eq!(game.fighters[target].vx, facing * 8.4);
            assert_eq!(
                fighter_pose(&game.fighters[target], game.phase, target == 1, 0),
                ("hit_heavy", 0)
            );
            assert!(game.events.iter().any(|event| matches!(event,Event::Hit{direction,kind:Move::Heavy,..} if *direction==facing)));
            let x = game.fighters[target].x;
            let attack_tick = game.fighters[owner].attack.unwrap().tick;
            for _ in 0..11 {
                game.step([Input::default(); 2]);
            }
            assert_eq!(game.fighters[target].x, x);
            assert_eq!(game.fighters[owner].attack.unwrap().tick, attack_tick);
            for _ in 0..8 {
                game.step([Input::default(); 2]);
            }
            assert!((game.fighters[target].x - x).abs() > 35.0);
            assert_eq!(
                fighter_pose(&game.fighters[target], game.phase, target == 1, 0),
                ("hit_heavy", 1)
            );
            let snapshot = Snapshot::capture(&game);
            let mut restored = snapshot.restore();
            for _ in 0..70 {
                game.step([Input::default(); 2]);
                restored.step([Input::default(); 2]);
                assert_eq!(Snapshot::capture(&game), Snapshot::capture(&restored));
            }
        }
    }
}

#[test]
fn heavy_follow_through_and_whiff_recovery_cannot_invent_late_contact() {
    let mut game = ready(0, 1.0, 300.0);
    game.step([
        Input {
            heavy: true,
            ..Input::default()
        },
        Input::default(),
    ]);
    for _ in 1..19 {
        game.step([Input::default(); 2]);
    }
    assert_eq!(
        Move::Heavy.phase(game.fighters[0].attack.unwrap().tick),
        AttackPhase::FollowThrough
    );
    game.fighters[1].x = game.fighters[0].x + 70.0;
    for _ in 19..50 {
        game.step([Input::default(); 2]);
    }
    assert_eq!(game.fighters[1].hp, MAX_HP);
    assert!(game.fighters[0].attack.is_none());
}
