use super::*;
fn ready() -> Match {
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    game.fighters[0].x = 280.0;
    game.fighters[1].x = 350.0;
    game
}
fn ticks(game: &mut Match, n: usize, inputs: [Input; 2]) {
    for i in 0..n {
        let mut input = inputs;
        if i > 0 {
            for p in &mut input {
                p.clear_edges();
            }
        }
        game.step(input);
    }
}
#[test]
fn light_windup_precedes_contact_and_each_attack_hits_only_once() {
    let mut g = ready();
    let attack = Input {
        light: true,
        ..Input::default()
    };
    ticks(&mut g, 1, [attack, Input::default()]);
    assert_eq!(g.fighters[1].hp, MAX_HP);
    assert_eq!(g.fighters[0].attack.unwrap().tick, 1);
    ticks(
        &mut g,
        Move::Light.startup() as usize,
        [Input::default(); 2],
    );
    assert_eq!(g.fighters[1].hp, MAX_HP - 45);
    ticks(&mut g, 30, [Input::default(); 2]);
    assert_eq!(g.fighters[1].hp, MAX_HP - 45);
}

#[test]
fn solar_club_costs_energy_and_has_a_recoverable_knockdown() {
    let mut g = ready();
    press_to_contact(
        &mut g,
        Move::SolarClub,
        [
            Input {
                special2: true,
                ..Input::default()
            },
            Input::default(),
        ],
    );
    assert_eq!(g.fighters[1].hp, 780);
    assert_eq!(g.fighters[1].knockdown, 63);
    assert!(g.fighters[0].energy < 30.0);
    ticks(&mut g, 80, [Input::default(); 2]);
    assert_eq!(g.fighters[1].knockdown, 0);
    assert_eq!(g.fighters[1].stun, 0);
}

#[test]
fn kick_keeps_low_and_airborne_levels_through_its_windup() {
    let mut g = ready();
    press_to_contact(
        &mut g,
        Move::Kick,
        [
            Input {
                down: true,
                kick: true,
                ..Input::default()
            },
            Input::default(),
        ],
    );
    assert_eq!(g.fighters[0].attack.unwrap().level, HitLevel::Low);
    assert_eq!(g.fighters[1].hp, 910);
    assert_eq!(Move::Kick.startup(), 7);
    ticks(&mut g, 15, [Input::default(); 2]);
    assert!(g.fighters[0].crouching);
    let mut g = ready();
    g.fighters[0].y = 20.0;
    g.step([
        Input {
            kick: true,
            ..Input::default()
        },
        Input::default(),
    ]);
    assert_eq!(g.fighters[0].attack.unwrap().level, HitLevel::Overhead);
}
#[test]
fn recovery_rejects_new_attack() {
    let mut g = ready();
    g.step([
        Input {
            heavy: true,
            ..Input::default()
        },
        Input::default(),
    ]);
    g.step([
        Input {
            light: true,
            ..Input::default()
        },
        Input::default(),
    ]);
    assert_eq!(g.fighters[0].attack.unwrap().kind, Move::Heavy);
}
#[test]
fn holding_away_blocks_without_melee_damage() {
    let mut g = ready();
    ticks(
        &mut g,
        (Move::Light.startup() + 1) as usize,
        [
            Input {
                light: true,
                ..Input::default()
            },
            Input {
                right: true,
                ..Input::default()
            },
        ],
    );
    assert_eq!(g.fighters[1].hp, MAX_HP);
    assert!(g.fighters[1].guard_flash > 0);
    ticks(&mut g, 14, [Input::default(); 2]);
    assert_eq!(g.fighters[1].hp, MAX_HP);
}
#[test]
fn low_requires_crouching_guard() {
    let mut g = ready();
    g.fighters[1].input.right = true;
    g.resolve_hit(0, Move::Heavy, HitLevel::Low, 280.0);
    assert_eq!(g.fighters[1].hp, 865);
    let mut g = ready();
    g.fighters[1].input.right = true;
    g.fighters[1].crouching = true;
    g.resolve_hit(0, Move::Heavy, HitLevel::Low, 280.0);
    assert_eq!(g.fighters[1].hp, 1000);
}
#[test]
fn jump_lands_on_floor() {
    let mut g = ready();
    ticks(
        &mut g,
        75,
        [
            Input {
                jump: true,
                ..Input::default()
            },
            Input::default(),
        ],
    );
    assert_eq!(g.fighters[0].y, 0.0);
    assert_eq!(g.fighters[0].vy, 0.0);
}
#[test]
fn pushboxes_hold_at_wall() {
    let mut g = ready();
    g.fighters[0].x = ARENA_LEFT;
    g.fighters[1].x = ARENA_LEFT + 15.0;
    g.step([Input::default(); 2]);
    assert!((g.fighters[1].x - g.fighters[0].x) >= 47.99);
}
#[test]
fn solar_costs_energy_and_spawns_exactly_once() {
    let mut g = ready();
    g.fighters[1].x = 580.0;
    ticks(
        &mut g,
        (Move::Solar.startup() + 1) as usize,
        [
            Input {
                special: true,
                ..Input::default()
            },
            Input::default(),
        ],
    );
    assert_eq!(g.projectiles.len(), 1);
    assert!(g.fighters[0].energy < 50.0);
    assert_eq!(Move::Solar.startup(), 20);
    let mut shots = 1;
    for _ in 0..70 {
        g.step([Input::default(); 2]);
        shots += g.events.iter().filter(|e| matches!(e, Event::Shot)).count();
    }
    assert_eq!(shots, 1);
}
#[test]
fn no_solar_without_energy() {
    let mut g = ready();
    g.fighters[0].energy = 10.0;
    g.step([
        Input {
            special: true,
            ..Input::default()
        },
        Input::default(),
    ]);
    assert!(g.fighters[0].attack.is_none());
}
#[test]
fn timeout_tie_replays_round_without_awarding_win() {
    let mut g = ready();
    g.time_left = 1;
    g.step([Input::default(); 2]);
    assert!(matches!(g.phase, Phase::RoundEnd { winner: None, .. }));
    ticks(
        &mut g,
        Match::ROUND_RESULT_TICKS as usize,
        [Input::default(); 2],
    );
    assert_eq!(g.round, 2);
    assert_eq!(g.phase, Phase::Intro(75));
    assert_eq!(g.wins, [0, 0]);
    assert_eq!(g.fighters[0].hp, 1000);
}
#[test]
fn first_to_two_reaches_match_end() {
    let mut g = ready();
    g.wins = [1, 0];
    g.fighters[1].hp = 0;
    g.step([Input::default(); 2]);
    ticks(&mut g, 120, [Input::default(); 2]);
    assert_eq!(g.phase, Phase::MatchEnd { winner: 0 });
}
#[test]
fn hitstop_freezes_timer_and_motion() {
    let mut g = ready();
    g.hitstop = 5;
    let before = g.time_left;
    let x = g.fighters[0].x;
    ticks(
        &mut g,
        5,
        [
            Input {
                right: true,
                ..Input::default()
            },
            Input::default(),
        ],
    );
    assert_eq!(g.time_left, before);
    assert_eq!(g.fighters[0].x, x);
}
#[test]
fn same_tick_inputs_produce_same_replay() {
    let mut a = ready();
    let mut b = ready();
    for i in 0..600 {
        let input = [
            Input {
                right: i % 100 < 50,
                light: i % 29 == 0,
                ..Input::default()
            },
            a.cpu_input(),
        ];
        a.step(input);
        b.step(input);
    }
    for i in 0..2 {
        assert_eq!(a.fighters[i].hp, b.fighters[i].hp);
        assert_eq!(a.fighters[i].x, b.fighters[i].x);
    }
    assert_eq!(a.phase, b.phase);
}
