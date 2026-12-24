use std::collections::BTreeMap;

use creator_fighter::{
    Attack, AttackPhase, Event, Fighter, HitLevel, Input, Match, Move, Phase, ARENA_LEFT,
    ARENA_RIGHT, MAX_HP,
};
use serde_json::{json, Value};

#[derive(Clone, Copy)]
struct Case {
    owner: usize,
    facing: f32,
    location: &'static str,
    separation: i32,
    age: u16,
}

#[derive(Clone, Copy)]
enum Response {
    NeutralLight,
    Light,
    Kick,
    Throw,
    Jump,
    Walk,
}

impl Response {
    fn name(self) -> &'static str {
        match self {
            Self::NeutralLight => "neutral Light",
            Self::Light => "toward+Light",
            Self::Kick => "toward+Kick",
            Self::Throw => "toward+Throw",
            Self::Jump => "toward+jump",
            Self::Walk => "toward+walk",
        }
    }

    fn input(self, direction: f32, first: bool) -> Input {
        Input {
            left: direction < 0.0 && !matches!(self, Self::NeutralLight),
            right: direction > 0.0 && !matches!(self, Self::NeutralLight),
            light: first && matches!(self, Self::NeutralLight | Self::Light),
            kick: first && matches!(self, Self::Kick),
            throw: first && matches!(self, Self::Throw),
            jump: first && matches!(self, Self::Jump),
            ..Input::default()
        }
    }
}

fn setup(case: Case) -> Match {
    let separation = case.separation as f32;
    let left = match case.location {
        "left-wall" => ARENA_LEFT,
        "right-wall" => ARENA_RIGHT - separation,
        _ => 512.0 - separation / 2.0,
    };
    let (attacker, defender) = if case.facing > 0.0 {
        (left, left + separation)
    } else {
        (left + separation, left)
    };
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    game.fighters[case.owner] = Fighter::new(attacker, case.facing);
    game.fighters[1 - case.owner] = Fighter::new(defender, -case.facing);
    game.fighters[case.owner].attack = Some(Attack {
        id: creator_fighter::AttackId::from_move(Move::Heavy, HitLevel::Mid),
        kind: Move::Heavy,
        tick: case.age - 1,
        connected: false,
        confirmed_at: None,
        level: HitLevel::Mid,
    });
    game
}

fn separation(game: &Match) -> f32 {
    (game.fighters[0].x - game.fighters[1].x).abs()
}

fn guard(owner: usize) -> [Input; 2] {
    let mut inputs = [Input::default(); 2];
    inputs[1 - owner].guard = true;
    inputs
}

fn overlap(case: Case, pose: &str, frame: usize) -> bool {
    let game = setup(case);
    let hit = game.fighters[case.owner]
        .hitbox_for_pose("heavy_impact", 3)
        .unwrap();
    game.fighters[1 - case.owner]
        .hurtboxes_for_pose(pose, frame)
        .iter()
        .any(|&hurt| hit.overlaps(hurt))
}

// Correction is confined to non-contact ticks before the defender can act.
fn step(game: &mut Match, inputs: [Input; 2], owner: usize, candidate: bool) -> bool {
    let attacker = &game.fighters[owner];
    let victim = &game.fighters[1 - owner];
    let correction = candidate
        && game.hitstop == 0
        && attacker.y == 0.0
        && attacker.attack.is_some_and(|attack| {
            attack.kind == Move::Heavy
                && attack.connected
                && attack.confirmed_at.is_none()
                && (18..22).contains(&attack.tick)
        });
    let expected = if correction {
        assert!(victim.stun > 0 && victim.blockstun);
        assert!(victim.attack.is_none() && game.grapple.is_none());
        assert!(attacker.stun == 0 && attacker.vx == 0.0);
        assert!(separation(game) > 48.0);
        let next_victim = victim.x + victim.vx;
        let transferred_wall_push = next_victim - next_victim.clamp(ARENA_LEFT, ARENA_RIGHT);
        Some(
            ((attacker.x - attacker.facing).clamp(ARENA_LEFT, ARENA_RIGHT) - transferred_wall_push)
                .clamp(ARENA_LEFT, ARENA_RIGHT),
        )
    } else {
        None
    };
    game.step(inputs);
    if let Some(expected) = expected {
        assert!(game.events.is_empty());
        assert!(separation(game) > 48.0);
        assert!(game.fighters[owner]
            .attack
            .is_some_and(|attack| attack.kind.phase(attack.tick) == AttackPhase::FollowThrough));
        game.fighters[owner].x = expected;
    }
    correction
}

fn first_block(case: Case) -> Option<Match> {
    let mut game = setup(case);
    game.step(guard(case.owner));
    let contacts: Vec<_> = game
        .events
        .iter()
        .filter(|event| {
            matches!(
                event,
                Event::Hit {
                    kind: Move::Heavy,
                    ..
                }
            )
        })
        .collect();
    assert_eq!(contacts.len(), usize::from(overlap(case, "block", 1)));
    if contacts.is_empty() {
        assert!(!game.fighters[case.owner].attack.unwrap().connected);
        return None;
    }
    assert!(matches!(contacts[0], Event::Hit { blocked: true, .. }));
    assert_eq!(game.fighters[case.owner].attack.unwrap().tick, case.age);
    assert!(game.fighters[case.owner]
        .attack
        .unwrap()
        .confirmed_at
        .is_none());
    assert_eq!(game.fighters[1 - case.owner].stun, 9);
    assert_eq!(game.fighters[1 - case.owner].hp, MAX_HP);
    Some(game)
}

fn reference(mut game: Match, owner: usize, candidate: bool) -> (u64, u64, f32, usize) {
    let contact_tick = game.tick;
    let mut first_legal = None;
    let mut post_block = None;
    let mut corrections = 0;
    while game.fighters[owner].attack.is_some() {
        if game.hitstop == 0 && game.fighters[1 - owner].stun == 0 && first_legal.is_none() {
            first_legal = Some(game.tick + 1 - contact_tick);
            post_block = Some(separation(&game));
        }
        corrections += usize::from(step(&mut game, guard(owner), owner, candidate));
        assert!(game.tick - contact_tick < 70);
    }
    assert_eq!(corrections, if candidate { 4 } else { 0 });
    assert_eq!(first_legal, Some(13));
    (
        game.tick - contact_tick,
        first_legal.unwrap(),
        post_block.unwrap(),
        corrections,
    )
}

fn response(
    mut game: Match,
    owner: usize,
    candidate: bool,
    action: Response,
    neutral_at: u64,
    first_legal: u64,
) -> Value {
    let contact_tick = game.tick;
    let mut first = true;
    let mut accepted = None;
    let mut contact = None;
    let mut minimum_separation = separation(&game);
    let mut first_input_separation = None;
    let mut last_separation = separation(&game);
    let mut last_height = 0.0;
    while game.tick - contact_tick < neutral_at {
        let eligible = game.hitstop == 0 && game.fighters[1 - owner].stun == 0;
        let mut inputs = guard(owner);
        let issuing_first = eligible && first;
        if eligible {
            if first {
                assert_eq!(game.tick + 1 - contact_tick, first_legal);
                first_input_separation = Some(separation(&game));
            }
            inputs[1 - owner] = action.input(-game.fighters[owner].facing, first);
            first = false;
        }
        step(&mut game, inputs, owner, candidate);
        let elapsed = game.tick - contact_tick;
        let defender = &game.fighters[1 - owner];
        if issuing_first {
            let started = match action {
                Response::NeutralLight | Response::Light | Response::Kick | Response::Throw => game
                    .events
                    .iter()
                    .any(|event| matches!(event, Event::Swing(_))),
                Response::Jump => defender.y > 0.0,
                Response::Walk => defender.walking,
            };
            assert!(started);
            accepted = Some(elapsed);
        }
        minimum_separation = minimum_separation.min(separation(&game));
        last_separation = separation(&game);
        last_height = defender.y;
        for event in &game.events {
            let kind = match event {
                Event::Hit {
                    kind: Move::Light,
                    blocked: false,
                    ..
                } if matches!(action, Response::NeutralLight | Response::Light) => Some("contact"),
                Event::Hit {
                    kind: Move::Kick,
                    blocked: false,
                    ..
                } if matches!(action, Response::Kick) => Some("contact"),
                Event::ThrowCapture { attacker, .. }
                    if *attacker == 1 - owner && matches!(action, Response::Throw) =>
                {
                    Some("capture")
                }
                _ => None,
            };
            if let Some(kind) = kind {
                assert!(game.fighters[owner].hp < MAX_HP || kind == "capture");
                contact = Some(json!({"kind":kind,"elapsed":elapsed,"separation":last_separation}));
            }
        }
        if contact.is_some() {
            break;
        }
    }
    let punish = contact
        .as_ref()
        .is_some_and(|v| v["elapsed"].as_u64().unwrap() < neutral_at);
    assert_eq!(accepted, Some(first_legal));
    json!({
        "response":action.name(), "accepted_elapsed":accepted,
        "first_input_separation":first_input_separation, "punish_before_neutral":punish,
        "first_contact_or_capture":contact, "minimum_separation":minimum_separation,
        "last_separation":last_separation,"last_height":last_height,
    })
}

fn unchanged_contract() {
    assert_eq!(
        (
            Move::Heavy.startup(),
            Move::Heavy.active(),
            Move::Heavy.follow_through(),
            Move::Heavy.recovery()
        ),
        (14, 4, 8, 24)
    );
    assert_eq!(Move::Heavy.damage(), 135);
    let fighter = Fighter::new(512.0, 1.0);
    for (frame, coordinates) in [(3, [61.0, 68.0, 79.0, 29.0]), (4, [59.0, 33.0, 70.0, 49.0])] {
        let hit = fighter.hitbox_for_pose("heavy_impact", frame).unwrap();
        assert_eq!([hit.x - fighter.x, hit.y, hit.w, hit.h], coordinates);
    }
    for owner in [0, 1] {
        for facing in [-1.0, 1.0] {
            for location in ["center", "left-wall", "right-wall"] {
                for distance in [96, 300] {
                    let case = Case {
                        owner,
                        facing,
                        location,
                        separation: distance,
                        age: 1,
                    };
                    let mut baseline = setup(case);
                    let mut candidate = baseline.clone();
                    let start = baseline.fighters[owner].x;
                    let mut first_hit = None;
                    for age in 1..=50 {
                        baseline.step([Input::default(); 2]);
                        assert!(!step(&mut candidate, [Input::default(); 2], owner, true));
                        assert_eq!(baseline, candidate);
                        if baseline.events.iter().any(|event| {
                            matches!(
                                event,
                                Event::Hit {
                                    kind: Move::Heavy,
                                    blocked: false,
                                    ..
                                }
                            )
                        }) {
                            first_hit.get_or_insert(age);
                        }
                        if age <= 14 {
                            assert!(baseline.fighters[owner].hitbox().is_none());
                        }
                    }
                    assert_eq!(first_hit, if distance == 96 { Some(15) } else { None });
                    assert_eq!(
                        baseline.fighters[1 - owner].hp,
                        MAX_HP - if distance == 96 { 135 } else { 0 }
                    );
                    if location == "center" {
                        assert_eq!(
                            baseline.fighters[owner].x,
                            start + if distance == 300 { 8.0 * facing } else { 0.0 }
                        );
                    }
                }
            }
        }
    }
}

fn assert_mirrored(previous: &Value, current: &Value) {
    match (previous, current) {
        (Value::Number(a), Value::Number(b)) if a.is_f64() || b.is_f64() => {
            assert!((a.as_f64().unwrap() - b.as_f64().unwrap()).abs() < 0.002);
        }
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(a.len(), b.len());
            for (left, right) in a.iter().zip(b) {
                assert_mirrored(left, right);
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            assert_eq!(a.len(), b.len());
            for (key, left) in a {
                assert_mirrored(left, &b[key]);
            }
        }
        _ => assert_eq!(previous, current),
    }
}

fn main() {
    unchanged_contract();
    let base = Case {
        owner: 0,
        facing: 1.0,
        location: "center",
        separation: 0,
        age: 15,
    };
    let boundary = |pose, frame| {
        (48..=260)
            .rev()
            .find(|&distance| {
                overlap(
                    Case {
                        separation: distance,
                        ..base
                    },
                    pose,
                    frame,
                )
            })
            .unwrap()
    };
    let guard_tip = boundary("block", 1);
    let idle_tips: Vec<_> = (0..6).map(|frame| boundary("idle", frame)).collect();
    let mut distances = vec![96, 144, 176];
    distances.extend(145..=184);
    distances.extend(196..=209);
    distances.extend(guard_tip - 3..=guard_tip + 3);
    distances.sort_unstable();
    distances.dedup();
    let mut rows = Vec::new();
    let mut mirrored = BTreeMap::new();
    let mut blocked = 0;
    let mut noncontacts = 0;
    let mut successes = BTreeMap::<String, usize>::new();
    for candidate in [false, true] {
        for owner in [0, 1] {
            for facing in [-1.0, 1.0] {
                for location in ["center", "left-wall", "right-wall"] {
                    for age in 15..=18 {
                        for &distance in &distances {
                            let case = Case {
                                owner,
                                facing,
                                location,
                                separation: distance,
                                age,
                            };
                            let variant = if candidate {
                                "candidate-minus4"
                            } else {
                                "baseline-minus8"
                            };
                            let mut row = json!({"variant":variant,"owner":owner,"facing":facing,"location":location,"contact_age":age,"starting_separation":distance,"geometry_guard_overlap":overlap(case,"block",1)});
                            if let Some(game) = first_block(case) {
                                blocked += 1;
                                let (neutral, first_legal, post_block, corrections) =
                                    reference(game.clone(), owner, candidate);
                                assert_eq!(neutral, u64::from(50 - age) + 3);
                                let responses: Vec<_> = [
                                    Response::NeutralLight,
                                    Response::Light,
                                    Response::Kick,
                                    Response::Throw,
                                    Response::Jump,
                                    Response::Walk,
                                ]
                                .into_iter()
                                .map(|action| {
                                    let result = response(
                                        game.clone(),
                                        owner,
                                        candidate,
                                        action,
                                        neutral,
                                        first_legal,
                                    );
                                    if result["punish_before_neutral"] == true {
                                        *successes
                                            .entry(format!("{variant}/{}", action.name()))
                                            .or_default() += 1;
                                    }
                                    result
                                })
                                .collect();
                                row["blocked"] = json!(true);
                                row["first_contact_elapsed"] = json!(0);
                                row["defender_first_legal_elapsed"] = json!(first_legal);
                                row["attacker_neutral_elapsed_uninterrupted"] = json!(neutral);
                                row["attacker_first_legal_elapsed_uninterrupted"] =
                                    json!(neutral + 1);
                                row["defender_advantage_ticks"] = json!(neutral + 1 - first_legal);
                                row["post_block_separation_at_first_legal"] = json!(post_block);
                                row["candidate_correction_ticks"] = json!(corrections);
                                row["responses"] = json!(responses);
                                let canonical_wall = match (location, facing > 0.0) {
                                    ("left-wall", true) | ("right-wall", false) => "attacker-wall",
                                    ("right-wall", true) | ("left-wall", false) => "defender-wall",
                                    _ => "center",
                                };
                                let key = (candidate, canonical_wall, age, distance);
                                let signature =
                                    json!([neutral, first_legal, post_block, responses]);
                                if let Some(previous) = mirrored.insert(key, signature.clone()) {
                                    assert_mirrored(&previous, &signature);
                                }
                            } else {
                                noncontacts += 1;
                                row["blocked"] = json!(false);
                                row["responses"] = json!([]);
                            }
                            rows.push(row);
                        }
                    }
                }
            }
        }
    }
    println!(
        "{}",
        json!({
            "build": creator_fighter::build_info::current().json(),
            "method":"Headless real Match contact and response fixture; Heavy inserted unconnected at age-1, then actual guarded collision at15..18. No earlier active history is asserted. Candidate changes only grounded blocked Heavy follow-through19..22 from-2 to-1 per tick using fixture correction after Match::step; wall transfer is reconstructed and corrections assert no contact, pushbox overlap or actionable defender.",
            "time_basis":"Elapsed Match ticks after Heavy contact, including3 shared hitstop ticks. First legal means input consumed by advance, one tick after stun reaches0. Neutral deadline is measured on an uninterrupted reference; a response on that deadline is not a punish before neutral.",
            "limits":"Neutral Light uses no direction and resolves StandPunch; toward+Light resolves ForwardPunch. Others issue a single toward+attack edge, then held toward. Jump and walk are movement probes and cannot deal damage. Standing guard only; no human reactions, blind A/B, airborne/crouching guards, delayed walking attacks, input buffers or balance/fairness claim. Late-active contact is a conditional state insertion, not proof of a natural approach history.",
            "guard_last_integer_overlap":guard_tip,"idle_last_integer_overlaps":idle_tips,
            "separations":distances,"scenario_count":rows.len(),"blocked_scenarios":blocked,
            "noncontact_scenarios":noncontacts,"punish_counts":successes,
            "unchanged_contract":{"startup":14,"active":4,"follow_through":8,"recovery":24,"damage":135,"standing":[61,68,79,29],"low":[59,33,70,49],"hit_and_whiff_full_state_equality":true},
            "rows":rows,
        })
    );
}
