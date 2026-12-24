use super::{CharacterId, Grapple, Match, ThrowPose, ARENA_LEFT, ARENA_RIGHT};

pub const HIGH_THROW_RELEASE_AGE: u16 = 44;
pub const HIGH_THROW_TOSS_AGE: u16 = 16;
const LANDING_SEPARATION: f32 = 96.0;
const FLOOR_MARGIN: f32 = 176.0;

pub(super) fn offset(age: u16, victim: CharacterId) -> (f32, f32) {
    if age < HIGH_THROW_TOSS_AGE {
        let frame = super::powerhouse_pose::throw_frame(age);
        let (x, y) = super::throw_motion::attached(CharacterId::Powerhouse, victim, frame, frame);
        return (x, if age < 8 { 0.0 } else { y });
    }
    let (x, y) = super::throw_motion::attached(CharacterId::Powerhouse, victim, 1, 1);
    let before = super::throw_motion::hips(victim, 1);
    let after = super::throw_motion::hips(victim, 2);
    let start_x = x - before[0] + after[0];
    let start_y = (y + before[1] - after[1]).max(0.0);
    let progress = f32::from(
        age.saturating_sub(HIGH_THROW_TOSS_AGE)
            .min(HIGH_THROW_RELEASE_AGE - HIGH_THROW_TOSS_AGE),
    ) / f32::from(HIGH_THROW_RELEASE_AGE - HIGH_THROW_TOSS_AGE);
    (
        start_x + (LANDING_SEPARATION - start_x) * progress,
        start_y * (1.0 - progress) + 2320.0 * progress * (1.0 - progress),
    )
}

impl Match {
    pub(super) fn bind_high_throw(&mut self, grapple: Grapple) {
        let final_anchor = if grapple.direction > 0.0 {
            grapple.anchor.clamp(
                ARENA_LEFT + FLOOR_MARGIN,
                ARENA_RIGHT - FLOOR_MARGIN - LANDING_SEPARATION,
            )
        } else {
            grapple.anchor.clamp(
                ARENA_LEFT + FLOOR_MARGIN + LANDING_SEPARATION,
                ARENA_RIGHT - FLOOR_MARGIN,
            )
        };
        let progress =
            f32::from(grapple.age.saturating_sub(8)) / f32::from(HIGH_THROW_RELEASE_AGE - 8);
        let (offset, height) = offset(grapple.age, self.fighters[1 - grapple.attacker].character);
        let separation = offset * grapple.direction;
        let anchor = (grapple.anchor + (final_anchor - grapple.anchor) * progress.min(1.0)).clamp(
            ARENA_LEFT.max(ARENA_LEFT - separation),
            ARENA_RIGHT.min(ARENA_RIGHT - separation),
        );
        for index in 0..2 {
            let fighter = &mut self.fighters[index];
            let attacker = index == grapple.attacker;
            fighter.x = anchor
                + if attacker {
                    0.0
                } else {
                    offset * grapple.direction
                };
            fighter.facing = if attacker {
                grapple.direction
            } else {
                -grapple.direction
            };
            fighter.y = if attacker { 0.0 } else { height };
            fighter.vx = 0.0;
            fighter.vy = 0.0;
            fighter.guarding = false;
            fighter.walking = false;
            fighter.crouching = false;
            fighter.taunt = 0;
            fighter.buffered_move = None;
            fighter.buffered_jump = 0;
            fighter.throw_character = CharacterId::Powerhouse;
            fighter.throw_pose = Some(if attacker {
                ThrowPose::Attacker(grapple.age)
            } else {
                ThrowPose::Victim(grapple.age)
            });
        }
    }
}
