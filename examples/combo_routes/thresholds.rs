use super::*;

fn committed(result: &Value, finisher: AttackId) -> bool {
    let name = format!("{finisher:?}");
    result["trace"]
        .as_array()
        .unwrap()
        .iter()
        .any(|event| event["start"] == name)
}

pub(super) fn run() {
    let mut rows = Vec::new();
    for attacker in [CharacterId::Striker, CharacterId::Powerhouse] {
        for victim in [CharacterId::Striker, CharacterId::Powerhouse] {
            for follow in [false, true] {
                for ender in [AttackId::Solar, AttackId::SolarClub] {
                    let mut route = vec![AttackId::StandPunch];
                    if follow {
                        route.push(AttackId::FollowPunch);
                    }
                    route.extend([AttackId::StandKick, AttackId::Heavy, ender]);
                    for gap in [48.0, 64.0, 70.0] {
                        for delay in [0, 3, 6] {
                            let mut brackets = Vec::new();
                            for player in 0..2 {
                                for facing in [-1.0, 1.0] {
                                    for placement in 0..3 {
                                        let mut characters = [victim; 2];
                                        characters[player] = attacker;
                                        let mut low = 0.0_f32;
                                        let mut high = ender.spec().meter_cost;
                                        for _ in 0..18 {
                                            let mid = (low + high) * 0.5;
                                            let result = measure(
                                                &route,
                                                ProbeCase {
                                                    characters,
                                                    player,
                                                    facing,
                                                    placement,
                                                    gap,
                                                    delay,
                                                    starting_meter: mid,
                                                    approach: false,
                                                    approach_delay: 0,
                                                },
                                            );
                                            if committed(&result, ender) {
                                                high = mid;
                                            } else {
                                                low = mid;
                                            }
                                        }
                                        let below = measure(
                                            &route,
                                            ProbeCase {
                                                characters,
                                                player,
                                                facing,
                                                placement,
                                                gap,
                                                delay,
                                                starting_meter: low,
                                                approach: false,
                                                approach_delay: 0,
                                            },
                                        );
                                        let at = measure(
                                            &route,
                                            ProbeCase {
                                                characters,
                                                player,
                                                facing,
                                                placement,
                                                gap,
                                                delay,
                                                starting_meter: high,
                                                approach: false,
                                                approach_delay: 0,
                                            },
                                        );
                                        assert!(!committed(&below, ender));
                                        assert!(committed(&at, ender));
                                        brackets.push(json!({"player":player,"facing":facing,"placement":placement,
                                            "unaffordable_start":low,"affordable_start":high,
                                            "true_route_at_affordable_start":at["true"],
                                            "first_success_trace":at["trace"],"route_metrics":at["route_metrics"]}));
                                    }
                                }
                            }
                            rows.push(
                                json!({"attacker":attacker.as_str(),"victim":victim.as_str(),
                                "route":route.iter().map(|id|format!("{id:?}")).collect::<Vec<_>>(),
                                "gap":gap,"confirm_delay_gameplay_ticks":delay,"cases":brackets}),
                            );
                        }
                    }
                }
            }
        }
    }
    println!("{}",serde_json::to_string_pretty(&json!({"schema":1,
        "build":creator_fighter::build_info::current().json(),"coverage":rows,
        "method":"18-step affordability bisection, verified adjacent false/true brackets; a committed ender is not necessarily a true combo. One fresh special edge; ordinary six-tick buffer retained.",
        "human_balance":"unverified"})).unwrap());
}
