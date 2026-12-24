use creator_fighter::{Box2, Fighter, ARENA_LEFT, ARENA_RIGHT};

fn extended(mut hit: Box2, facing: f32) -> Box2 {
    hit.w += 6.0;
    if facing < 0.0 {
        hit.x -= 6.0;
    }
    hit
}

fn main() {
    let mut rows = Vec::new();
    for facing in [-1.0, 1.0] {
        for location in ["center", "attacker-wall", "defender-wall"] {
            for idle_frame in 0..6 {
                let geometry = |separation: f32| {
                    let origin = match (location, facing > 0.0) {
                        ("attacker-wall", true) => ARENA_LEFT,
                        ("attacker-wall", false) => ARENA_RIGHT,
                        ("defender-wall", true) => ARENA_RIGHT - separation,
                        ("defender-wall", false) => ARENA_LEFT + separation,
                        _ => 512.0,
                    };
                    let attacker = Fighter::new(origin, facing);
                    let defender = Fighter::new(origin + separation * facing, -facing);
                    let current = attacker.hitbox_for_pose("heavy_impact", 3).unwrap();
                    let candidate = extended(current, facing);
                    let hurt = defender.hurtboxes_for_pose("idle", idle_frame);
                    (
                        hurt.iter().any(|&h| current.overlaps(h)),
                        hurt.iter().any(|&h| candidate.overlaps(h)),
                    )
                };
                let boundary = (48..=260)
                    .rev()
                    .find(|&separation| geometry(separation as f32).0)
                    .unwrap();
                let mut separations = vec![169, 171, 173, 175, 177, 179];
                separations.extend(boundary - 1..=boundary + 8);
                separations.sort_unstable();
                separations.dedup();
                for separation in separations {
                    let (current, candidate) = geometry(separation as f32);
                    assert!(!current || candidate);
                    let centered = {
                        let a = Fighter::new(512.0, facing);
                        let b = Fighter::new(512.0 + separation as f32 * facing, -facing);
                        let hit = a.hitbox_for_pose("heavy_impact", 3).unwrap();
                        let hurt = b.hurtboxes_for_pose("idle", idle_frame);
                        (
                            hurt.iter().any(|&h| hit.overlaps(h)),
                            hurt.iter().any(|&h| extended(hit, facing).overlaps(h)),
                        )
                    };
                    assert_eq!((current, candidate), centered);
                    rows.push(serde_json::json!({
                        "facing": facing, "location": location, "idle_frame": idle_frame,
                        "separation": separation, "current": current, "candidate_plus6": candidate,
                        "current_last_integer_hit": boundary,
                    }));
                }
            }
        }
    }
    let base = Fighter::new(512.0, 1.0);
    let standing = base.hitbox_for_pose("heavy_impact", 3).unwrap();
    let low = base.hitbox_for_pose("heavy_impact", 4).unwrap();
    println!(
        "{}",
        serde_json::json!({
            "method": "Read-only authored standing pose overlap; candidate adds only 6 to forward width. No move timing, motion, low pose, gameplay or network feature is changed.",
            "standing_local": [standing.x-512.0, standing.y, standing.w, standing.h],
            "low_local_unchanged": [low.x-512.0, low.y, low.w, low.h],
            "rows": rows,
        })
    );
}
