//! Headless diagnostics: deterministic fixtures are not estimates of human TTK.
use creator_fighter::{
    combat::telemetry::{independently_actionable, RoundTelemetry},
    AttackId, ComboScaling, Input, Match, Move, Phase, ARENA_LEFT, ARENA_RIGHT, MAX_HP,
};
use serde_json::{json, Value};

fn command(kind: Move) -> Input {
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

fn advance(game: &mut Match, telemetry: &mut RoundTelemetry, inputs: [Input; 2]) {
    let before = game.clone();
    game.step(inputs);
    telemetry
        .observe(&before, game)
        .expect("contiguous confirmed fixture");
}

fn route(
    scaling: ComboScaling,
    moves: &[Move],
    player: usize,
    facing: f32,
    placement: &str,
) -> Value {
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    game.combo_scaling = scaling;
    let left = match placement {
        "left_wall" => ARENA_LEFT,
        "right_wall" => ARENA_RIGHT - 70.0,
        _ => 280.0,
    };
    let (attacker, victim) = if facing > 0.0 {
        (left, left + 70.0)
    } else {
        (left + 70.0, left)
    };
    game.fighters[player].x = attacker;
    game.fighters[1 - player].x = victim;
    game.fighters[player].facing = facing;
    game.fighters[1 - player].facing = -facing;
    let mut telemetry = RoundTelemetry::default();
    let mut next = 0;
    let mut last_contacts = 0;
    for tick in 0..350 {
        let mut inputs = [Input::default(); 2];
        inputs[1 - player] = Input {
            left: facing < 0.0,
            right: facing > 0.0,
            ..Input::default()
        };
        if tick == 0 || (game.hitstop > 0 && last_contacts >= next && next < moves.len()) {
            inputs[player] = command(moves[next]);
            next += 1;
        }
        // The first starter is deliberately unguarded; subsequent away tests continuity.
        if tick <= usize::from(moves[0].startup()) {
            inputs[1 - player] = Input::default();
        }
        advance(&mut game, &mut telemetry, inputs);
        last_contacts += game
            .events
            .iter()
            .filter(|e| {
                matches!(e,
            creator_fighter::Event::Hit { attacker, blocked: false, .. } if *attacker == player)
            })
            .count();
        if tick > 100
            && game
                .fighters
                .iter()
                .all(|f| f.attack.is_none() && f.stun == 0)
            && game.projectiles.is_empty()
        {
            break;
        }
    }
    let metrics = telemetry.current.as_ref().unwrap();
    let expected_damage: i32 = moves
        .iter()
        .enumerate()
        .map(|(i, m)| scaling.damage(m.damage(), i as u16 + 1))
        .sum();
    let damage = MAX_HP - game.fighters[1 - player].hp;
    let continuous = last_contacts == moves.len()
        && metrics.routes.len() == 1
        && metrics.routes[0].contacts.len() == moves.len();
    json!({
        "moves": moves.iter().map(|m| format!("{m:?}")).collect::<Vec<_>>(),
        "player": player, "facing": facing, "placement": placement,
        "unblocked_contacts": last_contacts, "actual_damage": damage,
        "arithmetic_bound": expected_damage, "continuous": continuous,
        "continuity": if continuous { "continuous" } else { "discontinuous" },
        "classification": if continuous { "verified_true_route" } else { "pressure_or_reset_cancel" },
        "legal_hit_cancels": moves.windows(2).all(|pair| {
            AttackId::from_move(pair[0], creator_fighter::HitLevel::Mid)
                .can_cancel_into(AttackId::from_move(pair[1], creator_fighter::HitLevel::Mid))
        }),
        "evidence_scope": "this input-driven slot/facing/placement fixture against held guard",
        "matches_arithmetic": damage == expected_damage, "telemetry": metrics,
    })
}

fn random(seed: &mut u64) -> u64 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed
}

fn soak(scaling: ComboScaling, mut seed: u64, guard_dummy: bool) -> Value {
    let original_seed = seed;
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    game.combo_scaling = scaling;
    let mut telemetry = RoundTelemetry::default();
    let mut coverage = std::collections::BTreeMap::<String, u64>::new();
    let mut longest_victim_lockout = [0_u64; 2];
    let mut lockout_run = [0_u64; 2];
    let mut longest_block_lockout = [0_u64; 2];
    let mut block_run = [0_u64; 2];
    let mut total_rounds = 0;
    let mut damage = [0_i64; 2];
    let mut matches = 1;
    let mut variant = [0_usize; 2];
    for tick in 0..10_000 {
        if matches!(game.phase, Phase::MatchEnd { .. }) {
            total_rounds += telemetry.completed.len();
            for round in &telemetry.completed {
                for (p, amount) in damage.iter_mut().enumerate() {
                    *amount += round.players[p].damage_dealt;
                }
            }
            game = Match::new();
            game.phase = Phase::Fighting;
            game.combo_scaling = scaling;
            telemetry = RoundTelemetry::default();
            matches += 1;
        }
        let mut inputs = [Input::default(); 2];
        for player in 0..2 {
            if guard_dummy && player == 1 {
                inputs[player].guard = true;
                inputs[player].down = tick % 120 < 60;
                continue;
            }
            let f = &game.fighters[player];
            let toward_right = game.fighters[1 - player].x >= f.x;
            let distance = (game.fighters[1 - player].x - f.x).abs();
            let value = random(&mut seed);
            let attacking = distance <= 140.0
                && (independently_actionable(&game, player)
                    || (game.hitstop > 0 && value.is_multiple_of(3)));
            inputs[player].left = !toward_right && distance > 60.0;
            inputs[player].right = toward_right && distance > 60.0;
            if attacking {
                match variant[player] % 12 {
                    0 => {
                        inputs[player].light = true;
                        inputs[player].left = false;
                        inputs[player].right = false;
                    }
                    1 => {
                        inputs[player].light = true;
                        inputs[player].down = true;
                    }
                    2 => {
                        inputs[player].light = true;
                        inputs[player].left = !toward_right;
                        inputs[player].right = toward_right;
                    }
                    3 => {
                        inputs[player].kick = true;
                        inputs[player].left = false;
                        inputs[player].right = false;
                    }
                    4 => {
                        inputs[player].kick = true;
                        inputs[player].down = true;
                    }
                    5 => {
                        inputs[player].kick = true;
                        inputs[player].left = !toward_right;
                        inputs[player].right = toward_right;
                    }
                    6 => inputs[player].heavy = true,
                    7 => inputs[player].special = true,
                    8 => inputs[player].special2 = true,
                    9 => inputs[player].throw = true,
                    10 => inputs[player].jump = true,
                    _ => inputs[player].kick = true,
                }
                variant[player] += 1;
            }
            if value.is_multiple_of(19) {
                inputs[player].jump = true;
            }
            if value.is_multiple_of(23) {
                inputs[player].guard = true;
            }
        }
        advance(&mut game, &mut telemetry, inputs);
        assert!(
            game.projectiles.len() <= 8,
            "projectile population escaped bound"
        );
        assert!(
            game.fighters.iter().all(|f| f.x.is_finite()
                && f.y.is_finite()
                && f.x >= ARENA_LEFT
                && f.x <= ARENA_RIGHT
                && (0..=MAX_HP).contains(&f.hp)
                && (0.0..=100.0).contains(&f.energy)),
            "invalid fighter state"
        );
        for event in &game.events {
            if let creator_fighter::Event::AttackStarted { id, .. } = event {
                *coverage.entry(format!("{id:?}")).or_default() += 1;
            }
        }
        for player in 0..2 {
            let f = &game.fighters[player];
            let locked = game.phase == Phase::Fighting
                && ((f.stun > 0 && !f.blockstun)
                    || f.knockdown > 0
                    || matches!(f.throw_pose, Some(creator_fighter::ThrowPose::Victim(_))));
            lockout_run[player] = if locked { lockout_run[player] + 1 } else { 0 };
            longest_victim_lockout[player] =
                longest_victim_lockout[player].max(lockout_run[player]);
            assert!(
                lockout_run[player] < 600,
                "ten-second forced lockout requires investigation"
            );
            block_run[player] = if game.phase == Phase::Fighting && f.stun > 0 && f.blockstun {
                block_run[player] + 1
            } else {
                0
            };
            longest_block_lockout[player] = longest_block_lockout[player].max(block_run[player]);
            assert!(
                block_run[player] < 600,
                "ten-second block lockout requires investigation"
            );
        }
    }
    total_rounds += telemetry.completed.len();
    for round in &telemetry.completed {
        for (p, amount) in damage.iter_mut().enumerate() {
            *amount += round.players[p].damage_dealt;
        }
    }
    json!({ "seed": original_seed, "ticks": 10_000, "scenario": if guard_dummy { "held_guard_variant_cycle" } else { "seeded_two_policy_variant_cycle" },
        "matches": matches, "completed_rounds": total_rounds, "completed_round_damage": damage,
        "started_attack_coverage": coverage, "longest_observed_forced_lockout_ticks": longest_victim_lockout,
        "longest_observed_block_lockout_ticks": longest_block_lockout,
        "retained_rounds": telemetry.completed, "partial_round": telemetry.current,
        "claims": "bounded state and lockout smoke test; not proof of absence of every exploit or human TTK" })
}

fn main() {
    let routes: &[&[Move]] = &[
        &[Move::Heavy, Move::Solar],
        &[Move::Heavy, Move::SolarClub],
        &[Move::Kick, Move::Heavy, Move::Solar],
        &[Move::Kick, Move::Heavy, Move::SolarClub],
        &[Move::Light, Move::Heavy, Move::SolarClub],
        &[Move::Light, Move::Solar],
        &[Move::Light, Move::SolarClub],
        &[Move::Light, Move::Kick, Move::Heavy, Move::Solar],
        &[Move::Light, Move::Kick, Move::Heavy, Move::SolarClub],
    ];
    let mut variants = Vec::new();
    for scaling in [ComboScaling::Baseline, ComboScaling::ExtendedRounds] {
        let mut measured = Vec::new();
        for moves in routes {
            for player in 0..2 {
                for facing in [-1.0, 1.0] {
                    for placement in ["center", "left_wall", "right_wall"] {
                        measured.push(route(scaling, moves, player, facing, placement));
                    }
                }
            }
        }
        let failed = measured
            .iter()
            .filter(|r| r["continuous"] != true || r["matches_arithmetic"] != true)
            .count();
        variants.push(json!({ "scaling": format!("{scaling:?}"), "routes": measured, "failed_route_fixtures": failed,
            "soaks": [soak(scaling, 0x0043_5245_4154_4f52, true), soak(scaling, 0x0043_5245_4154_4f52, false)] }));
    }
    let raw = [
        AttackId::Heavy,
        AttackId::Solar,
        AttackId::SolarClub,
        AttackId::Throw,
    ]
    .map(|id| json!({"id": format!("{id:?}"), "damage": id.spec().damage}));
    println!("{}", serde_json::to_string_pretty(&json!({
        "schema": 2, "mode": "headless_muted_developer_evaluation", "human_ttk": "unverified",
        "build": creator_fighter::build_info::current().json(),
        "baseline": "default Baseline scaling; 1000 HP; same current normal geometry, raw damage and costs in both variants; not a historical v0.3.1 reconstruction",
        "raw_attacks": raw, "variants": variants,
        "limitations": "Synthetic policies and deterministic route bounds do not establish player balance, recognition, controller comfort, or audio quality. Failed routes are evidence, not silently replaced arithmetic."
    })).unwrap());
}
