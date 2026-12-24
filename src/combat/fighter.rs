use super::types::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Fighter {
    pub character: super::CharacterId,
    pub dumbbell_out: bool,
    pub throw_character: super::CharacterId,
    pub x: f32,
    /// Height above the floor, rather than screen Y.
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub facing: f32,
    pub hp: i32,
    pub energy: f32,
    pub attack: Option<Attack>,
    pub stun: u16,
    pub blockstun: bool,
    pub hit_confirmed: bool,
    pub guarding: bool,
    pub(super) guarded_ticks: u16,
    pub(super) buffered_move: Option<(super::AttackId, u16)>,
    pub(super) buffered_jump: u16,
    pub(super) jump_direction_latch: u8,
    pub guard_flash: u16,
    pub hit_flash: u16,
    pub hit_kind: Option<Move>,
    pub crouching: bool,
    pub walking: bool,
    pub input: Input,
    pub animation_tick: u16,
    pub walking_backward: bool,
    pub knockdown: u16,
    pub taunt: u16,
    pub landing: u16,
    pub throw_pose: Option<ThrowPose>,
    pub throw_protection: u16,
}
impl Fighter {
    pub fn new(x: f32, facing: f32) -> Self {
        Self {
            character: super::CharacterId::Faynominaal,
            dumbbell_out: false,
            throw_character: super::CharacterId::Faynominaal,
            x,
            y: 0.0,
            vx: 0.0,
            vy: 0.0,
            facing,
            hp: MAX_HP,
            energy: MAX_METER,
            attack: None,
            stun: 0,
            blockstun: false,
            hit_confirmed: false,
            guarding: false,
            guarded_ticks: 0,
            buffered_move: None,
            buffered_jump: 0,
            jump_direction_latch: 0,
            guard_flash: 0,
            hit_flash: 0,
            hit_kind: None,
            crouching: false,
            walking: false,
            input: Input::default(),
            animation_tick: 0,
            walking_backward: false,
            knockdown: 0,
            taunt: 0,
            landing: 0,
            throw_pose: None,
            throw_protection: 0,
        }
    }
    pub(super) fn can_guard(&self, level: HitLevel, source_x: f32) -> bool {
        let away = if source_x > self.x {
            self.input.left
        } else {
            self.input.right
        };
        (self.input.guard || away)
            && self.throw_pose.is_none()
            && self.y == 0.0
            && self.attack.is_none()
            && self.taunt == 0
            && (self.stun == 0 || self.blockstun)
            && self.knockdown == 0
            && match level {
                HitLevel::Low => self.crouching,
                HitLevel::Overhead => !self.crouching,
                HitLevel::Mid => true,
            }
    }
    pub(super) fn update_guard(&mut self, other_x: f32) {
        self.guarding = self.can_guard(HitLevel::Mid, other_x)
            && (self.input.guard
                || (other_x - self.x).abs() <= 170.0
                || self.blockstun
                || self.guard_flash > 0);
    }
}
