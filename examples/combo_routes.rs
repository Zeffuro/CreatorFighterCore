//! Input-driven route coverage against guard after the first confirmed hit.
use creator_fighter::combat::telemetry::RoundTelemetry;
use creator_fighter::{
    AttackId, AttackStance, CharacterId, Event, Input, Match, MatchRules, MoveFamily, Phase,
    ARENA_LEFT, ARENA_RIGHT, MAX_HP,
};
use serde_json::{json, Value};
#[path = "combo_routes/active_timing.rs"]
mod active_timing;
#[path = "combo_routes/thresholds.rs"]
mod thresholds;

const ROUTES: &[&[AttackId]] = &[
    &[
        AttackId::StandPunch,
        AttackId::FollowPunch,
        AttackId::StandKick,
    ],
    &[
        AttackId::StandPunch,
        AttackId::FollowPunch,
        AttackId::StandKick,
        AttackId::Heavy,
        AttackId::SolarClub,
    ],
    &[
        AttackId::StandPunch,
        AttackId::FollowPunch,
        AttackId::StandKick,
        AttackId::Heavy,
        AttackId::Solar,
    ],
    &[AttackId::Heavy, AttackId::SolarClub],
    &[AttackId::Heavy, AttackId::Solar],
    &[AttackId::StandPunch, AttackId::StandKick],
    &[AttackId::LowPunch, AttackId::LowKick],
    &[
        AttackId::StandPunch,
        AttackId::StandKick,
        AttackId::Heavy,
        AttackId::SolarClub,
    ],
    &[
        AttackId::LowPunch,
        AttackId::LowKick,
        AttackId::LowHeavy,
        AttackId::SolarClub,
    ],
    &[
        AttackId::StandPunch,
        AttackId::StandKick,
        AttackId::Heavy,
        AttackId::Solar,
    ],
    &[AttackId::ForwardPunch, AttackId::Heavy, AttackId::SolarClub],
    &[AttackId::ForwardKick, AttackId::Heavy, AttackId::SolarClub],
    &[AttackId::StandPunch, AttackId::Heavy, AttackId::SolarClub],
    &[AttackId::LowPunch, AttackId::LowHeavy, AttackId::SolarClub],
    &[AttackId::StandKick, AttackId::Heavy, AttackId::SolarClub],
];

fn command(id: AttackId, facing: f32) -> Input {
    Input {
        light: id.family() == MoveFamily::Punch,
        kick: id.family() == MoveFamily::Kick,
        heavy: id.family() == MoveFamily::Heavy,
        special: id == AttackId::Solar,
        special2: id == AttackId::SolarClub,
        down: id.spec().stance == AttackStance::Low,
        right: matches!(id, AttackId::ForwardPunch | AttackId::ForwardKick) && facing > 0.0,
        left: matches!(id, AttackId::ForwardPunch | AttackId::ForwardKick) && facing < 0.0,
        ..Input::default()
    }
}

#[derive(Clone, Copy)]
struct ProbeCase {
    characters: [CharacterId; 2],
    player: usize,
    facing: f32,
    placement: usize,
    gap: f32,
    delay: u16,
    starting_meter: f32,
    approach: bool,
    approach_delay: usize,
}

fn measure(route: &[AttackId], case: ProbeCase) -> Value {
    let ProbeCase {
        characters,
        player,
        facing,
        placement,
        gap,
        delay,
        starting_meter,
        approach,
        approach_delay,
    } = case;
    let mut game = Match::with_fighters(MatchRules::default(), characters);
    game.phase = Phase::Fighting;
    let left = match placement {
        0 => ARENA_LEFT,
        1 => 400.0,
        _ => ARENA_RIGHT - gap,
    };
    game.fighters[player].x = if facing > 0.0 { left } else { left + gap };
    game.fighters[1 - player].x = if facing > 0.0 { left + gap } else { left };
    game.fighters[player].facing = facing;
    game.fighters[1 - player].facing = -facing;
    game.fighters[player].energy = starting_meter;
    let mut metrics = RoundTelemetry::default();
    let mut next = 0;
    let mut pending = Some(0);
    let mut hits = 0;
    let mut blocked = 0;
    let mut continuous = true;
    let mut trace = Vec::new();
    let mut closest_finisher_miss: Option<(f32, Value)> = None;
    let mut finisher_entry_depth = None;
    for tick in 0..260 {
        let mut inputs = [Input::default(); 2];
        inputs[1 - player].guard = hits > 0;
        if approach && hits == 0 && tick >= approach_delay {
            inputs[1 - player].left = facing > 0.0;
            inputs[1 - player].right = facing < 0.0;
        }
        inputs[1 - player].down = hits > 0
            && next > 0
            && route[(next - 1).min(route.len() - 1)].spec().stance == AttackStance::Low;
        if next < route.len() {
            match pending {
                Some(0) => {
                    inputs[player] = command(route[next], facing);
                    next += 1;
                    pending = None;
                }
                Some(remaining) if game.hitstop == 0 => pending = Some(remaining - 1),
                _ => {}
            }
        }
        let before = game.clone();
        game.step(inputs);
        metrics
            .observe(&before, &game)
            .expect("consecutive route steps");
        for event in &game.events {
            match *event {
                Event::AttackStarted { player: owner, id } if owner == player => {
                    trace.push(json!({"tick":tick,"start":format!("{id:?}"),"meter":game.fighters[player].energy,"gap":(game.fighters[player].x-game.fighters[1-player].x).abs(),"stun":game.fighters[1-player].stun}));
                }
                Event::Hit {
                    attacker,
                    attack_id,
                    blocked: guarded,
                    combo_hit,
                    x,
                    direction,
                    ..
                } if attacker == player => {
                    if attack_id == AttackId::SolarClub && !guarded {
                        let hit = game.fighters[player]
                            .hitbox()
                            .expect("active finisher contact");
                        finisher_entry_depth = Some(if direction > 0.0 {
                            hit.x + hit.w - x
                        } else {
                            x - hit.x
                        });
                    }
                    trace.push(json!({"tick":tick,"hit":format!("{attack_id:?}"),"attack_tick":game.fighters[player].attack.map(|a|a.tick),"meter":game.fighters[player].energy,"blocked":guarded,"combo_hit":combo_hit,"gap":(game.fighters[player].x-game.fighters[1-player].x).abs(),
                        "attacker_root":[game.fighters[player].x,game.fighters[player].y],"victim_root":[game.fighters[1-player].x,game.fighters[1-player].y],"victim_stun":game.fighters[1-player].stun,"victim_knockdown":game.fighters[1-player].knockdown}));
                    if guarded {
                        blocked += 1;
                    } else {
                        hits += 1;
                        continuous &= combo_hit == hits;
                        if next < route.len() {
                            pending = Some(delay);
                        }
                    }
                }
                _ => {}
            }
        }
        if game.fighters[player]
            .attack
            .is_some_and(|attack| attack.id == AttackId::SolarClub && !attack.connected)
        {
            if let Some(hit) = game.fighters[player].hitbox() {
                for hurt in game.fighters[1 - player].hurtboxes() {
                    if hit.y < hurt.y + hurt.h && hit.y + hit.h > hurt.y {
                        let clearance = (hurt.x - hit.x - hit.w)
                            .max(hit.x - hurt.x - hurt.w)
                            .max(0.0);
                        if closest_finisher_miss
                            .as_ref()
                            .is_none_or(|(previous, _)| clearance < *previous)
                        {
                            closest_finisher_miss = Some((
                                clearance,
                                json!({"horizontal_clearance":clearance,"tick":tick,
                                "attack_tick":game.fighters[player].attack.unwrap().tick,"victim_stun":game.fighters[1-player].stun,
                                "hit":[hit.x,hit.y,hit.w,hit.h],"hurt":[hurt.x,hurt.y,hurt.w,hurt.h]}),
                            ));
                        }
                    }
                }
            }
        }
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
    json!({"player":player,"facing":facing,"placement":placement,"gap":gap,"approach_before_opener":approach,"approach_delay":approach_delay,
        "true":continuous && hits as usize == route.len(),"hits":hits,"blocked":blocked,
        "damage":MAX_HP-game.fighters[1-player].hp,"trace":trace,
        "starting_meter":starting_meter,"ending_meter":game.fighters[player].energy,
        "route_metrics":metrics.latest_route(player),"interval":metrics.latest_interval(player),
        "closest_finisher_miss":closest_finisher_miss.map(|(_, value)|value),
        "finisher_horizontal_entry_depth":finisher_entry_depth})
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let selected = args
        .iter()
        .find(|arg| !arg.starts_with("--"))
        .map(|id| CharacterId::from_id(id).expect("known fighter ID"));
    let extended = args.iter().any(|arg| arg == "--extended");
    let forward_ranges = args.iter().any(|arg| arg == "--forward-ranges");
    let ranges = forward_ranges || args.iter().any(|arg| arg == "--ranges");
    let proof = args.iter().any(|arg| arg == "--proof");
    if args.iter().any(|arg| arg == "--active-timing") {
        active_timing::run();
        return;
    }
    if args.iter().any(|arg| arg == "--thresholds") {
        thresholds::run();
        return;
    }
    let gaps = if ranges {
        (48..=120).map(|gap| gap as f32).collect()
    } else if proof {
        vec![48.0]
    } else if extended {
        vec![48.0, 64.0, 70.0, 100.0]
    } else {
        vec![48.0, 70.0, 100.0]
    };
    let meters = if extended {
        vec![
            0.0, 27.99, 28.0, 28.01, 35.99, 36.0, 36.01, 47.99, 48.0, 48.01, 55.99, 56.0, 56.01,
            60.0, 80.0, 100.0,
        ]
    } else if proof {
        vec![28.0, 48.0, 100.0]
    } else {
        vec![100.0]
    };
    let delays = if proof {
        vec![0]
    } else if ranges {
        vec![0, 3, 6]
    } else {
        vec![0, 3, 6, 9]
    };
    let mut ledger = Vec::new();
    let mut routes = ROUTES.to_vec();
    if extended || ranges || proof {
        routes.extend([
            &[AttackId::StandPunch, AttackId::StandKick, AttackId::Heavy][..],
            &[
                AttackId::StandPunch,
                AttackId::FollowPunch,
                AttackId::StandKick,
                AttackId::Heavy,
            ][..],
        ]);
    }
    if forward_ranges {
        routes.retain(|route| matches!(route[0], AttackId::ForwardPunch | AttackId::ForwardKick));
    }
    for attacker in [CharacterId::Striker, CharacterId::Powerhouse] {
        if selected.is_some_and(|character| character != attacker) {
            continue;
        }
        for victim in [CharacterId::Striker, CharacterId::Powerhouse] {
            for route in &routes {
                for &starting_meter in &meters {
                    for &gap in &gaps {
                        for &delay in &delays {
                            let mut cases = 0;
                            let mut true_routes = 0;
                            let mut hits = std::collections::BTreeMap::<String, usize>::new();
                            let mut first_failure = None;
                            let mut first_success = None;
                            let mut contact_timing =
                                std::collections::BTreeMap::<String, usize>::new();
                            let mut entry_min: Option<f64> = None;
                            let mut entry_max: Option<f64> = None;
                            for player in 0..2 {
                                for facing in [-1.0, 1.0] {
                                    for placement in 0..3 {
                                        let mut characters = [victim; 2];
                                        characters[player] = attacker;
                                        let result = measure(
                                            route,
                                            ProbeCase {
                                                characters,
                                                player,
                                                facing,
                                                placement,
                                                gap,
                                                delay,
                                                starting_meter,
                                                approach: false,
                                                approach_delay: 0,
                                            },
                                        );
                                        cases += 1;
                                        true_routes += usize::from(result["true"] == true);
                                        if let Some(contact) =
                                            result["trace"].as_array().and_then(|trace| {
                                                trace.iter().find(|item| item.get("hit").is_some())
                                            })
                                        {
                                            *contact_timing
                                                .entry(contact["attack_tick"].to_string())
                                                .or_default() += 1;
                                        }
                                        if let Some(depth) =
                                            result["finisher_horizontal_entry_depth"].as_f64()
                                        {
                                            entry_min = Some(
                                                entry_min
                                                    .map_or(depth, |previous| previous.min(depth)),
                                            );
                                            entry_max = Some(
                                                entry_max
                                                    .map_or(depth, |previous| previous.max(depth)),
                                            );
                                        }
                                        *hits
                                            .entry(format!(
                                                "{}hits/{}blocks/{}damage",
                                                result["hits"], result["blocked"], result["damage"]
                                            ))
                                            .or_default() += 1;
                                        if result["true"] != true && first_failure.is_none() {
                                            first_failure = Some(result);
                                        } else if result["true"] == true && first_success.is_none()
                                        {
                                            first_success = Some(result);
                                        }
                                    }
                                }
                            }
                            ledger.push(json!({"attacker":attacker.as_str(),"victim":victim.as_str(),
                            "route":route.iter().map(|id|format!("{id:?}")).collect::<Vec<_>>(),
                            "gap":gap,"confirm_delay_gameplay_ticks":delay,"cases":cases,
                            "starting_meter":starting_meter,"true_routes":true_routes,"outcomes":hits,"first_failure":first_failure,"first_success":first_success,
                            "opener_contact_attack_ticks":contact_timing,
                            "finisher_horizontal_entry_depth_min":entry_min,"finisher_horizontal_entry_depth_max":entry_max}));
                        }
                    }
                }
            }
        }
    }
    println!("{}",serde_json::to_string_pretty(&json!({"schema":2,"human_ttk":"unverified",
        "build":creator_fighter::build_info::current().json(),"coverage":ledger,
        "selected_attacker":selected.map(CharacterId::as_str),
        "scope":"all rows cover both slots, facings and center/both walls; target holds correct-height guard after first real hit"})).unwrap());
}
