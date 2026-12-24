use super::*;

fn ready() -> Match {
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    game.fighters[0].x = 280.0;
    game.fighters[1].x = 350.0;
    game
}

fn input(kind: Move) -> Input {
    let mut input = Input::default();
    match kind {
        Move::Light => input.light = true,
        Move::Kick => input.kick = true,
        Move::Heavy => input.heavy = true,
        Move::Solar => input.special = true,
        Move::SolarClub => input.special2 = true,
        Move::Throw => input.throw = true,
    }
    input
}

fn idle(game: &mut Match, ticks: usize) {
    for _ in 0..ticks {
        game.step([Input::default(); 2]);
    }
}

fn buffer_followup(game: &mut Match, kind: Move) {
    assert!(game.hitstop > 0);
    let guard = Input {
        right: true,
        ..Input::default()
    };
    game.step([input(kind), guard]);
    while game.hitstop > 0 {
        game.step([Input::default(), guard]);
    }
    game.step([Input::default(), guard]);
    while game.fighters[0]
        .attack
        .is_some_and(|a| a.kind == kind && a.kind.phase(a.tick) == AttackPhase::Startup)
    {
        assert!(game.fighters[1].stun > 0);
        game.step([Input::default(), guard]);
    }
}

#[test]
fn real_inputs_chain_light_kick_heavy_into_either_finisher() {
    for finisher in [Move::Solar, Move::SolarClub] {
        let mut game = ready();
        press_to_contact(
            &mut game,
            Move::Light,
            [input(Move::Light), Input::default()],
        );
        buffer_followup(&mut game, Move::Kick);
        assert_eq!(game.combos[0].hits, 2);
        buffer_followup(&mut game, Move::Heavy);
        assert_eq!(game.combos[0].hits, 3);
        buffer_followup(&mut game, finisher);
        for _ in 0..10 {
            if game.combos[0].hits == 4 {
                break;
            }
            assert!(game.combos[0].active);
            game.step([Input::default(); 2]);
        }
        let damage = 45 + 81 + 101 + finisher.combo_damage(4);
        assert_eq!(game.combos[0].hits, 4, "{finisher:?}");
        assert_eq!(game.combos[0].damage, damage);
        assert_eq!(game.fighters[1].hp, MAX_HP - damage);
        assert!(game.combos[0].active);
        idle(&mut game, 150);
        assert!(!game.combos[0].active);
    }
}

#[test]
fn whiffs_blocks_and_expired_windows_do_not_cancel() {
    let mut whiff = ready();
    whiff.fighters[1].x = 650.0;
    whiff.step([input(Move::Light), Input::default()]);
    whiff.step([input(Move::Kick), Input::default()]);
    assert_eq!(whiff.fighters[0].attack.unwrap().kind, Move::Light);
    idle(&mut whiff, 30);
    assert!(whiff.fighters[0].attack.is_none());
    assert_eq!(whiff.combos[0].hits, 0);

    let mut blocked = ready();
    press_to_contact(
        &mut blocked,
        Move::Light,
        [
            input(Move::Light),
            Input {
                right: true,
                ..Input::default()
            },
        ],
    );
    buffer_followup(&mut blocked, Move::Kick);
    assert_eq!(blocked.fighters[0].attack.unwrap().kind, Move::Light);
    assert_eq!(blocked.combos[0].hits, 0);
    assert!(!blocked.fighters[0].hit_confirmed);

    let mut late = ready();
    press_to_contact(
        &mut late,
        Move::Light,
        [input(Move::Light), Input::default()],
    );
    idle(
        &mut late,
        (Move::Light.hitstop(false) + Move::Light.cancel_window() + 1) as usize,
    );
    assert_eq!(late.fighters[0].attack.unwrap().tick, 15);
    late.step([input(Move::Kick), Input::default()]);
    assert_eq!(late.fighters[0].attack.unwrap().kind, Move::Light);
}

#[test]
fn chain_cannot_repeat_or_reverse_and_buffer_expires() {
    let mut game = ready();
    press_to_contact(&mut game, Move::Kick, [input(Move::Kick), Input::default()]);
    buffer_followup(&mut game, Move::Kick);
    assert_eq!(game.combos[0].hits, 1);
    assert_eq!(game.fighters[0].attack.unwrap().kind, Move::Kick);
    press_to_contact(
        &mut game,
        Move::Heavy,
        [input(Move::Heavy), Input::default()],
    );
    assert_eq!(game.combos[0].hits, 2);
    buffer_followup(&mut game, Move::Kick);
    assert_eq!(game.fighters[0].attack.unwrap().kind, Move::Heavy);
    idle(&mut game, 60);
    assert!(game.fighters[0].attack.is_none());
    assert_eq!(game.combos[0].hits, 2);
}

#[test]
fn blockstun_allows_guard_but_hitstun_does_not() {
    let mut game = ready();
    game.fighters[1].input.right = true;
    game.resolve_hit(0, Move::Light, HitLevel::Mid, 280.0);
    assert!(game.fighters[1].blockstun);
    game.resolve_hit(0, Move::Heavy, HitLevel::Mid, 280.0);
    assert_eq!(game.fighters[1].hp, MAX_HP);
    assert_eq!(game.combos[0].hits, 0);
    game.fighters[1].input.right = false;
    game.resolve_hit(0, Move::Light, HitLevel::Mid, 280.0);
    assert_eq!(game.fighters[1].guard_flash, 0);
    assert_eq!(
        fighter_pose(&game.fighters[1], Phase::Fighting, true, 0).0,
        "hit"
    );
    game.fighters[1].input.right = true;
    game.resolve_hit(0, Move::Heavy, HitLevel::Mid, 280.0);
    assert_eq!(game.combos[0].hits, 2);
    assert_eq!(game.fighters[1].hp, MAX_HP - 166);
}

#[test]
fn recovery_interruption_block_and_round_end_close_combos() {
    let mut game = ready();
    press_to_contact(
        &mut game,
        Move::Light,
        [input(Move::Light), Input::default()],
    );
    idle(&mut game, Move::Light.hitstop(false) as usize + 15);
    assert!(!game.combos[0].active);
    assert_eq!(game.combos[0].display_ticks, COMBO_DISPLAY_TICKS);
    game.fighters[1].x = game.fighters[0].x + 70.0;
    game.resolve_hit(0, Move::Kick, HitLevel::Mid, game.fighters[0].x);
    assert_eq!(game.combos[0].hits, 1);
    assert_eq!(game.combos[0].damage, 90);
    game.resolve_hit(1, Move::Light, HitLevel::Mid, game.fighters[1].x);
    assert!(!game.combos[0].active);
    assert!(game.fighters[0].buffered_move.is_none());
    game.fighters[1].stun = 0;
    game.fighters[1].input.right = true;
    game.resolve_hit(0, Move::Solar, HitLevel::Mid, game.fighters[0].x);
    assert!(!game.combos[0].active);
    assert_eq!(game.combos[0].damage, 90);
    game.hitstop = 0;
    game.time_left = 1;
    game.step([Input::default(); 2]);
    assert!(game.combos.iter().all(|combo| !combo.active));
    idle(&mut game, Match::ROUND_RESULT_TICKS as usize);
    assert!(game.combos.iter().all(|combo| combo.hits == 0));
}

#[test]
fn display_expires_and_overkill_counts_actual_damage() {
    let mut game = ready();
    game.fighters[1].hp = 20;
    press_to_contact(
        &mut game,
        Move::Heavy,
        [input(Move::Heavy), Input::default()],
    );
    assert_eq!(game.combos[0].damage, 20);
    assert!(!game.combos[0].active);
    idle(&mut game, COMBO_DISPLAY_TICKS as usize);
    assert_eq!(game.combos[0].display_ticks, 0);
}

#[test]
fn all_melee_active_ticks_include_the_last_tick() {
    for kind in [Move::Light, Move::Kick, Move::Heavy, Move::SolarClub] {
        let mut game = ready();
        game.fighters[1].x = 650.0;
        game.step([input(kind), Input::default()]);
        idle(&mut game, (kind.startup() + kind.active()) as usize - 2);
        game.fighters[1].x = game.fighters[0].x + 70.0;
        game.step([Input::default(); 2]);
        assert_eq!(game.fighters[1].hp, MAX_HP - kind.damage(), "{kind:?}");
    }
}

#[test]
fn knockdown_cannot_be_extended_by_melee_or_projectiles() {
    let mut game = ready();
    press_to_contact(
        &mut game,
        Move::SolarClub,
        [input(Move::SolarClub), Input::default()],
    );
    let hp = game.fighters[1].hp;
    let knockdown = game.fighters[1].knockdown;
    game.resolve_hit(0, Move::Solar, HitLevel::Mid, 280.0);
    assert_eq!(game.fighters[1].hp, hp);
    assert_eq!(game.fighters[1].knockdown, knockdown);
    assert_eq!(game.combos[0].hits, 1);
}

#[test]
fn directional_jumps_cross_both_ways_and_preserve_air_attack_momentum() {
    for direction in [-1.0, 1.0] {
        let mut game = ready();
        game.fighters[0].x = 420.0 - direction * 35.0;
        game.fighters[1].x = 420.0 + direction * 35.0;
        game.step([
            Input {
                jump: true,
                left: direction < 0.0,
                right: direction > 0.0,
                ..Input::default()
            },
            Input::default(),
        ]);
        let facing = game.fighters[0].facing;
        idle(&mut game, 18);
        let x = game.fighters[0].x;
        game.step([input(Move::Kick), Input::default()]);
        assert_eq!(game.fighters[0].facing, facing);
        assert!((game.fighters[0].x - x) * direction > 4.0);
        idle(&mut game, 65);
        assert!((game.fighters[0].x - game.fighters[1].x) * direction > 48.0);
        assert_eq!(game.fighters[0].y, 0.0);
        assert_eq!(game.fighters[0].vy, 0.0);
        assert_eq!(game.fighters[0].facing, -facing);
    }
}

#[test]
fn jumping_and_landing_at_both_walls_preserve_floor_separation() {
    for right_wall in [false, true] {
        for jumper in [0, 1] {
            let mut game = ready();
            let wall = if right_wall { ARENA_RIGHT } else { ARENA_LEFT };
            let direction = if right_wall { 1.0 } else { -1.0 };
            game.fighters[jumper].x = wall - direction * 48.0;
            game.fighters[1 - jumper].x = wall;
            let mut inputs = [Input::default(); 2];
            inputs[jumper] = Input {
                jump: true,
                right: right_wall,
                left: !right_wall,
                ..Input::default()
            };
            game.step(inputs);
            for _ in 0..90 {
                game.step([Input::default(); 2]);
                for f in &game.fighters {
                    assert!((ARENA_LEFT..=ARENA_RIGHT).contains(&f.x));
                }
                if game.fighters.iter().all(|f| f.y == 0.0) {
                    assert!((game.fighters[0].x - game.fighters[1].x).abs() >= 47.99);
                }
            }
        }
    }
}

#[test]
fn projectiles_reach_new_right_arena_edge() {
    let mut game = ready();
    game.fighters[0].x = 600.0;
    game.fighters[1].x = ARENA_RIGHT;
    game.step([input(Move::Solar), Input::default()]);
    idle(&mut game, 70 + Move::Solar.startup() as usize);
    assert_eq!(game.fighters[1].hp, MAX_HP - Move::Solar.damage());
}

#[test]
fn direct_punch_heavy_cancel_is_legal_but_the_defender_can_guard_the_gap() {
    for guarded in [false, true] {
        let mut game = ready();
        press_to_contact(
            &mut game,
            Move::Light,
            [input(Move::Light), Input::default()],
        );
        let mut follow = [
            input(Move::Heavy),
            Input {
                guard: guarded,
                ..Input::default()
            },
        ];
        game.step(follow);
        follow[0].clear_edges();
        while game.hitstop > 0 {
            game.step(follow);
        }
        game.step(follow);
        assert_eq!(game.fighters[0].attack.unwrap().id, AttackId::Heavy);
        while game.fighters[0].attack.unwrap().tick <= Move::Heavy.startup() {
            game.step(follow);
        }
        assert!(game.events.iter().any(
            |e| matches!(e,Event::Hit{attack_id:AttackId::Heavy,blocked,..}if *blocked==guarded)
        ));
        assert_eq!(
            game.fighters[1].hp,
            MAX_HP - 45 - if guarded { 0 } else { 135 }
        );
        assert_eq!(game.combos[0].hits, 1);
        assert_eq!(game.combos[0].active, !guarded);
    }
}
