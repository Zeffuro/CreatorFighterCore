use super::*;
use crate::replay::Snapshot;

fn airborne_ko(attacker: usize) -> Match {
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    game.fighters[0].x = 280.0;
    game.fighters[1].x = 350.0;
    game.wins[attacker] = 1;
    game.fighters[attacker].y = 20.0;
    game.fighters[attacker].vy = 3.0;
    game.fighters[1 - attacker].y = 40.0;
    game.fighters[1 - attacker].vy = -3.0;
    game.fighters[1 - attacker].hp = 30;
    let mut inputs = [Input::default(); 2];
    inputs[attacker].kick = true;
    press_to_contact(&mut game, Move::Kick, inputs);
    assert_eq!(game.fighters[1 - attacker].hp, 0);
    assert!(matches!(game.phase, Phase::RoundEnd { winner: Some(w), .. } if w == attacker));
    game
}

#[test]
fn airborne_ko_and_winner_land_without_more_damage_or_round_awards() {
    for attacker in [0, 1] {
        let mut game = airborne_ko(attacker);
        let hp = [game.fighters[0].hp, game.fighters[1].hp];
        let wins = game.wins;
        let time = game.time_left;
        let y = game.fighters[1 - attacker].y;
        assert!(y > 0.0);
        for _ in 0..110 {
            game.step(
                [Input {
                    light: true,
                    special: true,
                    jump: true,
                    ..Input::default()
                }; 2],
            );
            assert_eq!([game.fighters[0].hp, game.fighters[1].hp], hp);
            assert_eq!(game.wins, wins);
            assert_eq!(game.time_left, time);
            assert_eq!(game.round, 1);
            assert!(game.fighters.iter().all(|f| f.attack.is_none()));
            assert!(game.events.is_empty());
            assert_eq!(
                fighter_pose(&game.fighters[1 - attacker], game.phase, attacker == 0, 0).0,
                "knockdown"
            );
        }
        for fighter in &game.fighters {
            assert_eq!((fighter.y, fighter.vy), (0.0, 0.0));
            assert!((ARENA_LEFT..=ARENA_RIGHT).contains(&fighter.x));
        }
        for _ in 0..100 {
            game.step([Input::default(); 2]);
        }
        assert_eq!(game.phase, Phase::MatchEnd { winner: attacker });
        assert_eq!(game.wins, wins);
        assert_eq!(game.time_left, time);
    }
}

#[test]
fn result_gravity_and_hitstop_restore_deterministically() {
    let mut game = airborne_ko(0);
    let mut restored = Snapshot::capture(&game).restore();
    let initial = game.fighters[1].y;
    for tick in 0..160 {
        game.step([Input::default(); 2]);
        restored.step([Input::default(); 2]);
        assert_eq!(Snapshot::capture(&game), Snapshot::capture(&restored));
        if tick < Move::Kick.hitstop(false) as usize {
            assert_eq!(game.fighters[1].y, initial);
        }
    }
    assert_eq!(game.fighters[1].y, 0.0);
}

#[test]
fn match_end_also_settles_airborne_actors_and_clamps_walls() {
    let mut game = Match::new();
    game.phase = Phase::MatchEnd { winner: 0 };
    game.fighters[1].hp = 0;
    game.fighters[0].x = ARENA_LEFT;
    game.fighters[1].x = ARENA_RIGHT;
    for (index, fighter) in game.fighters.iter_mut().enumerate() {
        fighter.y = 80.0;
        fighter.vy = -4.0;
        fighter.vx = if index == 0 { -5.0 } else { 5.0 };
    }
    for _ in 0..60 {
        game.step([Input::default(); 2]);
    }
    assert!(game
        .fighters
        .iter()
        .all(|f| f.y == 0.0 && f.vy == 0.0 && f.vx == 0.0));
    assert_eq!(game.fighters[0].x, ARENA_LEFT);
    assert_eq!(game.fighters[1].x, ARENA_RIGHT);
    assert_eq!(game.phase, Phase::MatchEnd { winner: 0 });
}
