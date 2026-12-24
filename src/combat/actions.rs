use super::{fighter::Fighter, types::*, AttackId, AttackStance};

impl Fighter {
    pub(super) fn follow_through_motion(&mut self, attack: Attack) {
        if self.y != 0.0
            || attack.kind != Move::Heavy
            || attack.kind.phase(attack.tick) != AttackPhase::FollowThrough
            || attack.tick > attack.kind.startup() + attack.kind.active() + 4
        {
            return;
        }
        let step = if !attack.connected {
            2.0
        } else if attack.confirmed_at.is_none() {
            -2.0
        } else {
            0.0
        };
        self.x = (self.x + self.facing * step).clamp(ARENA_LEFT, ARENA_RIGHT);
    }

    pub(super) fn buffer_input(&mut self, input: Input) {
        let input = input.normalized().with_throw_chord();
        self.input = input;
        if input.guard {
            self.buffered_move = None;
            self.buffered_jump = 0;
            return;
        }
        if input.jump {
            self.buffered_jump = 6;
        }
        let kind = if input.throw {
            Some(Move::Throw)
        } else if input.special2 {
            Some(Move::SolarClub)
        } else if input.special {
            Some(Move::Solar)
        } else if input.kick {
            Some(Move::Kick)
        } else if input.heavy {
            Some(Move::Heavy)
        } else if input.light {
            Some(Move::Light)
        } else {
            None
        };
        if let Some(kind) = kind {
            let mut id = AttackId::resolve(kind, input, self.y > 0.0, self.facing);
            if id == AttackId::StandPunch
                && self.hit_confirmed
                && self.attack.is_some_and(|attack| {
                    attack.id == AttackId::StandPunch && attack.confirmed_at.is_some()
                })
            {
                id = AttackId::FollowPunch;
            }
            self.buffered_move = Some((id, 6));
        }
    }

    fn start_buffered_attack(&mut self, events: &mut Vec<Event>) -> bool {
        if self.input.guard {
            return false;
        }
        let Some((id, _)) = self.buffered_move else {
            return false;
        };
        let kind = id.move_kind();
        if self.character == super::CharacterId::Powerhouse
            && kind == Move::Solar
            && self.dumbbell_out
        {
            self.buffered_move = None;
            return false;
        }
        let spec = id.spec();
        if spec.stance == AttackStance::Air && self.y == 0.0 {
            self.buffered_move = None;
            return false;
        }
        let can_cancel = self.attack.is_some_and(|a| {
            self.hit_confirmed
                && self.y == 0.0
                && a.confirmed_at
                    .is_some_and(|contact| a.tick.saturating_sub(contact) <= a.kind.cancel_window())
                && a.id.can_cancel_into(id)
        });
        if id == AttackId::FollowPunch && !can_cancel {
            self.buffered_move = None;
            return false;
        }
        if self.attack.is_some() && !can_cancel {
            return false;
        }
        let cost = spec.meter_cost;
        if self.energy < cost || ((cost > 0.0 || kind == Move::Throw) && self.y > 0.0) {
            return false;
        }
        self.energy -= cost;
        self.animation_tick = 0;
        self.hit_confirmed = false;
        self.crouching = spec.stance == AttackStance::Low;
        self.buffered_move = None;
        self.attack = Some(Attack {
            id,
            kind,
            tick: 0,
            connected: false,
            confirmed_at: None,
            level: spec.hit_level,
        });
        events.push(Event::Swing(kind));
        true
    }

    pub(super) fn advance(&mut self, other_x: f32, events: &mut Vec<Event>) {
        let input = self.input;
        let was_walking = self.walking;
        let was_crouching = self.crouching;
        self.animation_tick = self.animation_tick.wrapping_add(1);
        let was_knocked_down = self.knockdown > 0;
        self.knockdown = self.knockdown.saturating_sub(1);
        self.throw_protection = self.throw_protection.saturating_sub(1);
        if was_knocked_down && self.knockdown == 0 {
            self.throw_protection = 5;
        }
        self.landing = self.landing.saturating_sub(1);
        self.guard_flash = self.guard_flash.saturating_sub(1);
        self.hit_flash = self.hit_flash.saturating_sub(1);
        self.walking = false;
        if self.y == 0.0 && self.attack.is_none() && self.stun == 0 {
            self.facing = if other_x >= self.x { 1.0 } else { -1.0 };
        }
        self.crouching = self.y == 0.0
            && self.knockdown == 0
            && self
                .attack
                .map_or(input.down, |a| a.id.spec().stance == AttackStance::Low);
        let stunned = self.stun > 0;
        if stunned {
            self.stun -= 1;
            self.x += self.vx;
            self.vx *= 0.84;
            if self.stun == 0 {
                self.throw_protection = 5;
                self.blockstun = false;
                self.hit_kind = None;
            }
        } else if self.taunt > 0 {
            self.taunt -= 1;
        } else {
            if self.attack.is_none() {
                let direction = i32::from(input.right) - i32::from(input.left);
                if self.y > 0.0 {
                    if self.jump_direction_latch > 0 && direction != 0 {
                        self.vx = direction as f32 * 4.8;
                        self.jump_direction_latch = 0;
                    } else {
                        self.vx = (self.vx + direction as f32 * 0.12).clamp(-4.8, 4.8);
                    }
                } else if !self.crouching && !input.guard {
                    self.x += direction as f32 * 3.36;
                    self.walking = direction != 0;
                }
                if self.buffered_jump > 0 && self.y == 0.0 {
                    self.buffered_jump = 0;
                    self.jump_direction_latch = if direction == 0 { 4 } else { 0 };
                    self.vx = direction as f32 * 4.8;
                    self.vy = 11.6;
                    self.y = 0.01;
                    self.crouching = false;
                    self.animation_tick = 0;
                }
            }
            let started = self.start_buffered_attack(events);
            if !started && self.attack.is_none() && input.taunt && self.y == 0.0 && !input.guard {
                self.taunt = 40;
                self.animation_tick = 0;
            }
        }
        if self.y > 0.0 || self.vy > 0.0 {
            if !stunned {
                self.x += self.vx;
            }
            self.y += self.vy;
            self.vy -= 0.38;
            if self.y <= 0.0 {
                self.y = 0.0;
                self.vy = 0.0;
                self.vx = 0.0;
                self.jump_direction_latch = 0;
                self.landing = 6;
                self.animation_tick = 0;
                if self
                    .buffered_move
                    .is_some_and(|(id, _)| id.spec().stance == AttackStance::Air)
                {
                    self.buffered_move = None;
                }
                if let Some(attack) = &mut self.attack {
                    let spec = attack.spec();
                    if spec.stance == AttackStance::Air {
                        // Match advances the age after landing; the next age is recovery.
                        attack.tick = attack.tick.max(spec.startup + spec.active + spec.follow);
                    }
                }
            }
        }
        self.walking_backward = self.walking
            && ((input.left && self.facing > 0.0) || (input.right && self.facing < 0.0));
        if self.walking != was_walking || self.crouching != was_crouching {
            self.animation_tick = 0;
        }
        self.x = self.x.clamp(ARENA_LEFT, ARENA_RIGHT);
        self.energy = (self.energy + 0.085).min(MAX_METER);
        self.buffered_jump = self.buffered_jump.saturating_sub(1);
        self.jump_direction_latch = self.jump_direction_latch.saturating_sub(1);
        self.buffered_move = self
            .buffered_move
            .and_then(|(kind, ticks)| (ticks > 1).then_some((kind, ticks.saturating_sub(1))));
    }
}
