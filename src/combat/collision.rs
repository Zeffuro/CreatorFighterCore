use std::{collections::BTreeMap, sync::OnceLock};

use super::{fighter_pose, AttackPhase, Box2, CharacterId, Fighter, Move, Phase};

struct FrameBoxes {
    hurt: Vec<Box2>,
    hit: Option<Box2>,
}

fn rectangle(value: &serde_json::Value) -> Box2 {
    let number = |index| value[index].as_f64().expect("collision coordinate") as f32;
    Box2 {
        x: number(0),
        y: number(1),
        w: number(2),
        h: number(3),
    }
}

fn profiles(source: &str) -> BTreeMap<String, Vec<FrameBoxes>> {
    let data: serde_json::Value = serde_json::from_str(source).expect("valid collision profiles");
    data["clips"]
        .as_object()
        .expect("collision clips")
        .iter()
        .map(|(name, frames)| {
            let frames = frames
                .as_array()
                .expect("collision frames")
                .iter()
                .map(|frame| FrameBoxes {
                    hurt: frame["hurt"]
                        .as_array()
                        .expect("hurtboxes")
                        .iter()
                        .map(rectangle)
                        .collect(),
                    hit: frame.get("hit").map(rectangle),
                })
                .collect();
            (name.clone(), frames)
        })
        .collect()
}

fn geometry(character: CharacterId, clip: &str, frame: usize) -> &'static FrameBoxes {
    if character == CharacterId::Powerhouse {
        static POWERHOUSE: OnceLock<BTreeMap<String, Vec<FrameBoxes>>> = OnceLock::new();
        let profiles =
            POWERHOUSE.get_or_init(|| profiles(include_str!("powerhouse_collision.json")));
        let frames = profiles
            .get(clip)
            .unwrap_or_else(|| panic!("Missing Powerhouse collision clip: {clip}"));
        return &frames[frame.min(frames.len() - 1)];
    }
    static PROFILES: OnceLock<BTreeMap<String, Vec<FrameBoxes>>> = OnceLock::new();
    let profiles = PROFILES.get_or_init(|| {
        let data: serde_json::Value = serde_json::from_str(include_str!("collision_profiles.json"))
            .expect("valid collision profiles");
        data["clips"]
            .as_object()
            .expect("collision clips")
            .iter()
            .map(|(name, frames)| {
                let frames = frames
                    .as_array()
                    .expect("collision frames")
                    .iter()
                    .map(|frame| FrameBoxes {
                        hurt: frame["hurt"]
                            .as_array()
                            .expect("hurtboxes")
                            .iter()
                            .map(rectangle)
                            .collect(),
                        hit: frame.get("hit").map(rectangle),
                    })
                    .collect();
                (name.clone(), frames)
            })
            .collect()
    });
    let frames = profiles
        .get(clip)
        .unwrap_or_else(|| panic!("Missing Striker collision clip: {clip}"));
    &frames[frame.min(frames.len() - 1)]
}

impl Fighter {
    fn place_box(&self, local: Box2) -> Box2 {
        Box2 {
            x: self.x
                + if self.facing > 0.0 {
                    local.x
                } else {
                    -local.x - local.w
                },
            y: self.y + local.y,
            ..local
        }
    }

    pub fn hurtboxes_for_pose(&self, clip: &str, frame: usize) -> Vec<Box2> {
        geometry(self.character, clip, frame)
            .hurt
            .iter()
            .map(|&b| self.place_box(b))
            .collect()
    }

    pub fn hurtboxes(&self) -> Vec<Box2> {
        let (clip, frame) = fighter_pose(self, Phase::Fighting, false, 0);
        self.hurtboxes_for_pose(clip, frame)
    }

    pub fn hurtbox(&self) -> Box2 {
        let boxes = self.hurtboxes();
        let left = boxes.iter().map(|b| b.x).fold(f32::INFINITY, f32::min);
        let bottom = boxes.iter().map(|b| b.y).fold(f32::INFINITY, f32::min);
        let right = boxes
            .iter()
            .map(|b| b.x + b.w)
            .fold(f32::NEG_INFINITY, f32::max);
        let top = boxes
            .iter()
            .map(|b| b.y + b.h)
            .fold(f32::NEG_INFINITY, f32::max);
        Box2 {
            x: left,
            y: bottom,
            w: right - left,
            h: top - bottom,
        }
    }

    pub fn pushbox(&self) -> Box2 {
        Box2 {
            x: self.x - 24.0,
            y: self.y,
            w: 48.0,
            h: 95.0,
        }
    }

    pub fn hitbox(&self) -> Option<Box2> {
        let attack = self.attack?;
        if (attack.spec().stance == super::AttackStance::Air && self.y == 0.0)
            || matches!(attack.kind, Move::Solar | Move::Throw)
            || attack.spec().phase(attack.tick) != AttackPhase::Active
        {
            return None;
        }
        let (clip, frame) = fighter_pose(self, Phase::Fighting, false, 0);
        self.hitbox_for_pose(clip, frame)
    }

    pub fn hitbox_for_pose(&self, clip: &str, frame: usize) -> Option<Box2> {
        geometry(self.character, clip, frame)
            .hit
            .map(|b| self.place_box(b))
    }

    pub(super) fn overlaps_hurtboxes(&self, hitbox: Box2) -> bool {
        self.hurtboxes().iter().any(|&b| hitbox.overlaps(b))
    }

    pub(super) fn contact_point(&self, hitbox: Box2, direction: f32) -> Option<(f32, f32)> {
        self.hurtboxes()
            .into_iter()
            .filter_map(|hurt| {
                let left = hurt.x.max(hitbox.x);
                let right = (hurt.x + hurt.w).min(hitbox.x + hitbox.w);
                let bottom = hurt.y.max(hitbox.y);
                let top = (hurt.y + hurt.h).min(hitbox.y + hitbox.h);
                (right > left && top > bottom).then_some((
                    (right - left) * (top - bottom),
                    (
                        if direction > 0.0 {
                            hurt.x
                        } else {
                            hurt.x + hurt.w
                        },
                        (bottom + top) * 0.5,
                    ),
                ))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, point)| point)
    }
}
