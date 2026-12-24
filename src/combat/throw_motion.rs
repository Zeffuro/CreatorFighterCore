use super::CharacterId;
use serde::Deserialize;
use std::{collections::BTreeMap, sync::OnceLock};

pub const THROW_TOSS_AGE: u16 = 17;

#[derive(Deserialize)]
struct Bindings {
    grip: [[f32; 2]; 3],
    collar: [[f32; 2]; 4],
    hips: [[f32; 2]; 4],
    landing_extent: f32,
}

#[derive(Deserialize)]
struct PowerhouseAttachments {
    clips: BTreeMap<String, Vec<Attachments>>,
}

#[derive(Deserialize)]
struct Attachments {
    grip: [f32; 2],
    collar: [f32; 2],
    hips: [f32; 2],
}

fn powerhouse_attachments(clip: &str, frame: usize) -> &'static Attachments {
    static DATA: OnceLock<PowerhouseAttachments> = OnceLock::new();
    &DATA
        .get_or_init(|| {
            serde_json::from_str(include_str!("powerhouse_attachments.json"))
                .expect("calibrated Powerhouse attachments")
        })
        .clips[clip][frame]
}

pub(super) fn grip(character: CharacterId, frame: usize) -> [f32; 2] {
    match character {
        CharacterId::Striker => bindings().grip[frame],
        CharacterId::Powerhouse => powerhouse_attachments("throw_over_attacker", frame).grip,
    }
}

pub(super) fn collar(character: CharacterId, frame: usize) -> [f32; 2] {
    match character {
        CharacterId::Striker => bindings().collar[frame],
        CharacterId::Powerhouse => powerhouse_attachments("throw_over_victim", frame).collar,
    }
}

pub(super) fn hips(character: CharacterId, frame: usize) -> [f32; 2] {
    match character {
        CharacterId::Striker => bindings().hips[frame],
        CharacterId::Powerhouse => powerhouse_attachments("throw_over_victim", frame).hips,
    }
}

fn bindings() -> &'static Bindings {
    static DATA: OnceLock<Bindings> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("throw_bindings.json"))
            .expect("calibrated throw attachments")
    })
}

pub(super) fn frames(age: u16) -> (usize, usize) {
    let attacker = if age < 8 {
        0
    } else if age < 16 {
        1
    } else {
        2
    };
    let victim = if age < 8 {
        0
    } else if age < 12 {
        1
    } else if age < THROW_TOSS_AGE {
        2
    } else {
        3
    };
    (attacker, victim)
}

pub(super) fn attached(
    attacker: CharacterId,
    victim: CharacterId,
    a: usize,
    v: usize,
) -> (f32, f32) {
    let hand = grip(attacker, a);
    let collar = collar(victim, v);
    (hand[0] + collar[0], (hand[1] - collar[1]).max(0.0))
}

#[cfg(test)]
pub(super) fn offset(age: u16) -> (f32, f32) {
    offset_for(age, CharacterId::Striker)
}

pub(super) fn offset_for(age: u16, victim_character: CharacterId) -> (f32, f32) {
    if age < THROW_TOSS_AGE {
        let (attacker, victim) = frames(age);
        let (x, y) = attached(CharacterId::Striker, victim_character, attacker, victim);
        return (x, if age < 8 { 0.0 } else { y });
    }
    let (x, y) = attached(CharacterId::Striker, victim_character, 2, 2);
    let before = hips(victim_character, 2);
    let after = hips(victim_character, 3);
    // Keep the hips continuous when the inverted pose becomes a falling pose.
    let start_x = x - before[0] + after[0];
    let start_y = (y + before[1] - after[1]).max(0.0);
    let progress = f32::from(age.saturating_sub(THROW_TOSS_AGE).min(7)) / 7.0;
    (
        start_x + (-128.0 - start_x) * progress,
        start_y * (1.0 - progress * progress),
    )
}

pub(super) fn landing_margin() -> f32 {
    (bindings().landing_extent - super::ARENA_LEFT).max(0.0)
}

impl super::Match {
    pub fn grapple_contact_points(&self) -> Option<[[f32; 2]; 2]> {
        let grapple = self.grapple?;
        let high = self.fighters[grapple.attacker].character == CharacterId::Powerhouse;
        if grapple.age
            >= if high {
                super::HIGH_THROW_TOSS_AGE
            } else {
                THROW_TOSS_AGE
            }
        {
            return None;
        }
        let (a, v) = if high {
            let frame = super::powerhouse_pose::throw_frame(grapple.age);
            (frame, frame)
        } else {
            frames(grapple.age)
        };
        let attacker = &self.fighters[grapple.attacker];
        let victim = &self.fighters[1 - grapple.attacker];
        let grip = grip(attacker.character, a);
        let collar = collar(victim.character, v);
        Some([
            [attacker.x + attacker.facing * grip[0], attacker.y + grip[1]],
            [victim.x + victim.facing * collar[0], victim.y + collar[1]],
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grip_and_collar_match_through_lift_and_hips_match_at_release() {
        let data = bindings();
        for age in 8..17 {
            let (a, v) = frames(age);
            let (x, y) = offset(age);
            assert_eq!(x - data.collar[v][0], data.grip[a][0]);
            assert_eq!(y + data.collar[v][1], data.grip[a][1]);
        }
        let (x, y) = offset(16);
        let (next_x, next_y) = offset(17);
        assert_eq!(x - data.hips[2][0], next_x - data.hips[3][0]);
        assert_eq!(y + data.hips[2][1], next_y + data.hips[3][1]);
        assert_eq!(offset(24), (-128.0, 0.0));
    }
}
