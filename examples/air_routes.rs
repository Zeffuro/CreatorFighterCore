//! Real-jump conversion probes; fixture outcomes do not estimate human TTK.
use creator_fighter::{
    replay::Snapshot, AttackId, ComboScaling, Event, Input, Match, Phase, ARENA_LEFT, ARENA_RIGHT,
    MAX_HP,
};
use serde::Serialize;
use serde_json::{json, Value};

#[derive(Clone, Copy)]
struct Case {
    air: AttackId,
    scaling: ComboScaling,
    player: usize,
    facing: f32,
    placement: &'static str,
    separation: f32,
    requested_age: u16,
}

#[derive(Serialize)]
struct Contact {
    id: String,
    tick: u64,
    flight_age: u16,
    attacker_height: f32,
    attack_age: u16,
    descending: bool,
    blocked: bool,
    combo_hit: u16,
    damage: i32,
}

#[derive(Serialize)]
struct ResultRow {
    air: String,
    scaling: String,
    player: usize,
    facing: f32,
    placement: &'static str,
    separation: f32,
    requested_flight_age: u16,
    request_height: Option<f32>,
    first_active_height: Option<f32>,
    first_active_flight_age: Option<u16>,
    first_active_descending: Option<bool>,
    actual_started_ids: Vec<String>,
    contacts: Vec<Contact>,
    contact_band: Option<&'static str>,
    landing_tick: Option<u64>,
    grounded_punch_start_tick: Option<u64>,
    outcome: &'static str,
    continuous_five_hits: bool,
    actual_damage: i32,
    arithmetic_bound: i32,
    final_tick: u64,
    final_snapshot_checksum: String,
}

fn command(id: AttackId) -> Input {
    match id {
        AttackId::AirPunch | AttackId::StandPunch => Input {
            light: true,
            ..Input::default()
        },
        AttackId::AirKick | AttackId::StandKick => Input {
            kick: true,
            ..Input::default()
        },
        AttackId::Heavy => Input {
            heavy: true,
            ..Input::default()
        },
        AttackId::SolarClub => Input {
            special2: true,
            ..Input::default()
        },
        _ => unreachable!("fixture command list is fixed"),
    }
}

fn checksum(game: &Match) -> String {
    let hash = format!("{:?}", Snapshot::capture(game))
        .bytes()
        .fold(0xcbf29ce484222325_u64, |value, byte| {
            (value ^ u64::from(byte)).wrapping_mul(0x100000001b3)
        });
    format!("{hash:016x}")
}

fn height_band(height: f32) -> &'static str {
    if height <= 40.0 {
        "deep"
    } else if height <= 100.0 {
        "mid"
    } else {
        "shallow"
    }
}

fn measure(case: Case) -> ResultRow {
    let ground = [
        AttackId::StandPunch,
        AttackId::StandKick,
        AttackId::Heavy,
        AttackId::SolarClub,
    ];
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    game.combo_scaling = case.scaling;
    let left = match case.placement {
        "left_wall" => ARENA_LEFT,
        "right_wall" => ARENA_RIGHT - case.separation,
        _ => 512.0 - case.separation * 0.5,
    };
    let roots = if case.facing > 0.0 {
        [left, left + case.separation]
    } else {
        [left + case.separation, left]
    };
    game.fighters[case.player].x = roots[0];
    game.fighters[case.player].facing = case.facing;
    game.fighters[1 - case.player].x = roots[1];
    game.fighters[1 - case.player].facing = -case.facing;
    let arithmetic_bound = std::iter::once(case.air)
        .chain(ground)
        .enumerate()
        .map(|(index, id)| case.scaling.damage(id.spec().damage, index as u16 + 1))
        .sum();
    let mut result = ResultRow {
        air: format!("{:?}", case.air),
        scaling: format!("{:?}", case.scaling),
        player: case.player,
        facing: case.facing,
        placement: case.placement,
        separation: case.separation,
        requested_flight_age: case.requested_age,
        request_height: None,
        first_active_height: None,
        first_active_flight_age: None,
        first_active_descending: None,
        actual_started_ids: vec![],
        contacts: vec![],
        contact_band: None,
        landing_tick: None,
        grounded_punch_start_tick: None,
        outcome: "tick_bound_reached",
        continuous_five_hits: false,
        actual_damage: 0,
        arithmetic_bound,
        final_tick: 0,
        final_snapshot_checksum: String::new(),
    };
    let mut flight_age = 0_u16;
    let mut air_requested = false;
    let mut air_hit = false;
    let mut next_ground = 0;
    let mut ground_requested = false;
    let mut ground_started = false;
    for iteration in 0..260 {
        let before = &game.fighters[case.player];
        let was_airborne = before.y > 0.0;
        let advancing = game.hitstop == 0;
        let mut inputs = [Input::default(); 2];
        inputs[1 - case.player].guard = air_hit;
        if iteration == 0 {
            inputs[case.player].jump = true;
        } else if !air_requested && flight_age == case.requested_age && was_airborne {
            inputs[case.player] = command(case.air);
            result.request_height = Some(before.y);
            air_requested = true;
        } else if air_hit
            && next_ground < ground.len()
            && !ground_requested
            && before.y == 0.0
            && (next_ground > 0 || before.attack.is_none())
        {
            // Air recovery must finish; later grounded hit-confirms may use their legal cancels.
            inputs[case.player] = command(ground[next_ground]);
            ground_requested = true;
        }
        game.step(inputs);
        let fighter = &game.fighters[case.player];
        if advancing && (was_airborne || fighter.y > 0.0) {
            flight_age += 1;
        }
        if result.first_active_height.is_none()
            && fighter.y > 0.0
            && fighter.attack.is_some_and(|a| {
                a.id == case.air && a.spec().phase(a.tick) == creator_fighter::AttackPhase::Active
            })
        {
            result.first_active_height = Some(fighter.y);
            result.first_active_flight_age = Some(flight_age);
            result.first_active_descending = Some(fighter.vy < 0.0);
        }
        if was_airborne && fighter.y == 0.0 && result.landing_tick.is_none() {
            result.landing_tick = Some(game.tick);
        }
        let mut stop = false;
        for event in &game.events {
            match *event {
                Event::AttackStarted { player, id } if player == case.player => {
                    result.actual_started_ids.push(format!("{id:?}"));
                    if next_ground < ground.len() && id == ground[next_ground] && ground_requested {
                        ground_started = true;
                        if next_ground == 0 {
                            result.grounded_punch_start_tick = Some(game.tick);
                        }
                    }
                }
                Event::Hit {
                    attacker,
                    attack_id,
                    blocked,
                    combo_hit,
                    damage,
                    ..
                } if attacker == case.player => {
                    let contact = Contact {
                        id: format!("{attack_id:?}"),
                        tick: game.tick,
                        flight_age,
                        attacker_height: fighter.y,
                        attack_age: fighter.attack.map_or(0, |a| a.tick),
                        descending: fighter.vy < 0.0,
                        blocked,
                        combo_hit,
                        damage,
                    };
                    result.contacts.push(contact);
                    if attack_id == case.air && !air_hit {
                        assert!(
                            fighter.y > 0.0,
                            "an airborne normal contacted from the floor"
                        );
                        air_hit = true;
                        result.contact_band = Some(height_band(fighter.y));
                    } else if air_hit
                        && next_ground < ground.len()
                        && attack_id == ground[next_ground]
                    {
                        if blocked {
                            result.outcome = "grounded_followup_guarded";
                            stop = true;
                        } else if combo_hit != next_ground as u16 + 2 {
                            result.outcome = "grounded_followup_started_new_combo";
                            stop = true;
                        } else {
                            next_ground += 1;
                            ground_requested = false;
                            ground_started = false;
                            if next_ground == ground.len() {
                                result.outcome = "continuous_five_hit_route";
                                result.continuous_five_hits = true;
                                stop = true;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        if stop {
            break;
        }
        if air_requested && !air_hit && fighter.y == 0.0 && fighter.attack.is_none() {
            result.outcome = "air_attempt_missed";
            break;
        }
        if ground_started && fighter.attack.is_none() && game.hitstop == 0 {
            result.outcome = "grounded_followup_whiffed";
            break;
        }
        if game.phase != Phase::Fighting {
            result.outcome = "round_ended";
            break;
        }
    }
    result.actual_damage = MAX_HP - game.fighters[1 - case.player].hp;
    result.final_tick = game.tick;
    result.final_snapshot_checksum = checksum(&game);
    if result.continuous_five_hits {
        assert_eq!(result.actual_damage, result.arithmetic_bound);
    }
    result
}

fn main() {
    let mut results = Vec::new();
    for scaling in [ComboScaling::Baseline, ComboScaling::ExtendedRounds] {
        for air in [AttackId::AirPunch, AttackId::AirKick] {
            for player in 0..2 {
                for facing in [-1.0, 1.0] {
                    for placement in ["center", "left_wall", "right_wall"] {
                        for separation in [48.0, 70.0] {
                            for requested_age in 2..=60 {
                                results.push(measure(Case {
                                    air,
                                    scaling,
                                    player,
                                    facing,
                                    placement,
                                    separation,
                                    requested_age,
                                }));
                            }
                        }
                    }
                }
            }
        }
    }
    let mut summaries = Vec::<Value>::new();
    let mut selected = std::collections::BTreeSet::<usize>::new();
    for scaling in ["Baseline", "ExtendedRounds"] {
        for air in ["AirPunch", "AirKick"] {
            let rows: Vec<_> = results
                .iter()
                .enumerate()
                .filter(|(_, r)| r.scaling == scaling && r.air == air)
                .collect();
            let true_routes: Vec<_> = rows
                .iter()
                .filter(|(_, r)| r.continuous_five_hits)
                .collect();
            let representative = true_routes
                .iter()
                .find(|(_, r)| r.contact_band == Some("deep"))
                .or_else(|| true_routes.first());
            let bands: Vec<_> = ["deep", "mid", "shallow"].into_iter().map(|band| json!({
                "band": band, "air_contacts": rows.iter().filter(|(_, r)| r.contact_band == Some(band)).count(),
                "continuous_routes": true_routes.iter().filter(|(_, r)| r.contact_band == Some(band)).count(),
                "first_active_attempts": rows.iter().filter(|(_, r)| r.first_active_height.is_some_and(|y| height_band(y) == band)).count()
            })).collect();
            for band in ["deep", "mid", "shallow"] {
                if let Some((index, _)) = rows
                    .iter()
                    .find(|(_, r)| r.contact_band == Some(band) && r.continuous_five_hits)
                    .or_else(|| rows.iter().find(|(_, r)| r.contact_band == Some(band)))
                    .or_else(|| {
                        rows.iter().find(|(_, r)| {
                            r.first_active_height
                                .is_some_and(|y| height_band(y) == band)
                        })
                    })
                {
                    selected.insert(*index);
                }
            }
            if let Some((index, _)) = rows.iter().find(|(_, r)| r.outcome == "air_attempt_missed") {
                selected.insert(*index);
            }
            summaries.push(json!({ "scaling": scaling, "air": air, "cases": rows.len(),
                "continuous_routes": true_routes.len(), "representative_case_id": representative.map(|(i, _)| i),
                "contact_height_bands": bands,
                "guarded_ground_followups": rows.iter().filter(|(_, r)| r.outcome == "grounded_followup_guarded").count() }));
        }
    }
    let coverage: Vec<_> = results.chunks(59).map(|rows| {
        let r = &rows[0];
        let codes: String = rows.iter().map(|row| match row.outcome {
            "air_attempt_missed" => 'M', "grounded_followup_guarded" => 'G',
            "continuous_five_hit_route" => 'T', "grounded_followup_whiffed" => 'W',
            "grounded_followup_started_new_combo" => 'N', "round_ended" => 'R', _ => 'B',
        }).collect();
        json!({ "air": r.air, "scaling": r.scaling, "player": r.player, "facing": r.facing,
            "placement": r.placement, "separation": r.separation, "requested_ages": [2,60], "outcomes": codes })
    }).collect();
    let all_cases = std::env::args().any(|arg| arg == "--all-cases");
    let cases: Vec<_> = results
        .iter()
        .enumerate()
        .filter(|(index, _)| all_cases || selected.contains(index))
        .map(|(index, row)| json!({"case_id": index, "result": row}))
        .collect();
    println!("{}", serde_json::to_string(&json!({
        "schema": 1, "build": creator_fighter::build_info::current().json(),
        "mode": "headless_muted_natural_neutral_jump_routes", "case_count": results.len(),
        "definitions": {"flight_age": "Advancing airborne steps since the actual jump input, including takeoff and landing; ordinary hitstop excluded.",
            "height_bands": "Actual attacker root height on first air contact: deep<=40, mid<=100, shallow>100 world pixels; measurement conventions.",
            "ground_followup": "First legal grounded Punch after retained air recovery, then fresh Kick/Heavy/Club hit-confirm edges; guard held after first air hit.",
            "coverage_outcomes": "One character per requested age2..60 inclusive: M air miss, G grounded followup guarded, T continuous five hits, W ground whiff, N new combo, R round end, B tick bound.",
            "checksum": "FNV-1a over the debug representation of Snapshot::capture(final Match), matching rollback diagnostic checksum semantics."},
        "limitations": "Finite neutral-jump ages2..60 at two close separations and three placements. No injected height/velocity, air cancels, recovery erasure, timing retune, diagonal/cross-up coverage or human TTK/recognition claim. Arithmetic is reported separately from actual continuity.",
        "summaries": summaries, "coverage": coverage,
        "case_detail": if all_cases { "all evaluated cases" } else { "selected height-band, successful-route and air-miss representatives; coverage includes every evaluated case" },
        "cases": cases
    })).unwrap());
}
