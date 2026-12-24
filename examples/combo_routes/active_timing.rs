use std::collections::BTreeMap;

use super::*;

const STARTERS: &[AttackId] = &[
    AttackId::StandPunch,
    AttackId::LowPunch,
    AttackId::ForwardPunch,
    AttackId::StandKick,
    AttackId::LowKick,
    AttackId::ForwardKick,
    AttackId::Heavy,
    AttackId::LowHeavy,
];

fn route(starter: AttackId) -> Vec<AttackId> {
    use AttackId::*;
    match starter {
        StandPunch => vec![StandPunch, StandKick, Heavy],
        LowPunch => vec![LowPunch, LowKick, LowHeavy],
        ForwardPunch | StandKick | ForwardKick => vec![starter, Heavy],
        LowKick => vec![LowKick, LowHeavy],
        Heavy | LowHeavy => vec![starter, SolarClub],
        _ => unreachable!(),
    }
}

pub(super) fn run() {
    let mut coverage = Vec::new();
    let mut missing_cells = 0;
    for attacker in [CharacterId::Striker, CharacterId::Powerhouse] {
        for victim in [CharacterId::Striker, CharacterId::Powerhouse] {
            for &starter in STARTERS {
                let route = route(starter);
                let spec = starter.spec();
                for player in 0..2 {
                    for facing in [-1.0, 1.0] {
                        for placement in 0..3 {
                            let mut characters = [victim; 2];
                            characters[player] = attacker;
                            let mut observed = BTreeMap::<u16, Value>::new();
                            let mut outcomes = Vec::new();
                            let mut first_whiff = None;
                            for approach_delay in 0..=2 {
                                if approach_delay > 0
                                    && (spec.startup + 1..=spec.startup + spec.active)
                                        .all(|age| observed.contains_key(&age))
                                {
                                    break;
                                }
                                for seed in 192..=576 {
                                    let gap = seed as f32 * 0.5;
                                    let result = measure(
                                        &route,
                                        ProbeCase {
                                            characters,
                                            player,
                                            facing,
                                            placement,
                                            gap,
                                            delay: 0,
                                            starting_meter: 100.0,
                                            approach: true,
                                            approach_delay,
                                        },
                                    );
                                    let age = result["trace"]
                                        .as_array()
                                        .unwrap()
                                        .iter()
                                        .find(|event| event.get("hit").is_some())
                                        .and_then(|event| event["attack_tick"].as_u64())
                                        .map(|age| age as u16);
                                    outcomes.push(json!([
                                        gap,
                                        approach_delay,
                                        age,
                                        result["true"],
                                        result["hits"],
                                        result["blocked"],
                                        result["damage"]
                                    ]));
                                    if let Some(age) = age {
                                        observed.entry(age).and_modify(|entry| {
                                        entry["cases"] = json!(entry["cases"].as_u64().unwrap()+1);
                                        entry["last_seed_gap"] = json!(gap);
                                    }).or_insert_with(||json!({"cases":1,"first_seed_gap":gap,"last_seed_gap":gap,"actual_state_and_contacts":result}));
                                    } else if first_whiff.is_none() {
                                        first_whiff = Some(result);
                                    }
                                }
                            }
                            let missing: Vec<_> = (spec.startup + 1..=spec.startup + spec.active)
                                .filter(|age| !observed.contains_key(age))
                                .collect();
                            missing_cells += usize::from(!missing.is_empty());
                            coverage.push(json!({"attacker":attacker.as_str(),"victim":victim.as_str(),
                                "starter":format!("{starter:?}"),"route":route.iter().map(|id|format!("{id:?}")).collect::<Vec<_>>(),
                                "player":player,"facing":facing,"placement":placement,"cases":outcomes.len(),
                                "actual_contact_ages":observed,"missing_active_ages":missing,"first_whiff":first_whiff,
                                "outcome_columns":["initial_separation","approach_start_delay","actual_contact_attack_age","true_route","hits","blocked","damage"],
                                "outcomes":outcomes}));
                        }
                    }
                }
            }
        }
    }
    println!("{}",serde_json::to_string(&json!({"schema":1,
        "build":creator_fighter::build_info::current().json(),"coverage":coverage,
        "missing_cells":missing_cells,"seed_range":[96.0,288.0],"seed_step":0.5,
        "method":"Stationary attacker; actual directional input walks defender inward until first real contact, then correct-height held guard. Missing-age cells retry with one/two initial neutral ticks before walking to vary authored walking pose. All contacts, damage, meter and recovery come from Match::step; no attack-age injection or collision edits.",
        "human_balance":"unverified"})).unwrap());
}
