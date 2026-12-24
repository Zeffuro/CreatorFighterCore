use super::{
    Attack, AttackPhase, Combo, Event, Grapple, HitLevel, Match, Move, ThrowPose, ARENA_LEFT,
    ARENA_RIGHT, COMBO_DISPLAY_TICKS,
};

pub const THROW_RANGE: f32 = 64.0;
pub const THROW_TECH_CHECKS: u16 = 8;
pub const THROW_RELEASE_AGE: u16 = 24;
const HOLD_SEPARATION: f32 = 48.0;
const LANDING_SEPARATION: f32 = 128.0;

impl Match {
    pub(super) fn clear_grapple(&mut self) {
        self.grapple = None;
        for fighter in &mut self.fighters {
            fighter.throw_pose = None;
        }
    }

    fn throw_eligible(&self, index: usize) -> bool {
        let f = &self.fighters[index];
        f.hp > 0
            && f.y == 0.0
            && f.stun == 0
            && !f.blockstun
            && f.knockdown == 0
            && f.throw_protection == 0
    }

    fn throw_attempt(&self, index: usize) -> bool {
        self.throw_eligible(index)
            && self.fighters[index].attack.is_some_and(|a| {
                a.kind == Move::Throw && !a.connected && a.kind.phase(a.tick) == AttackPhase::Active
            })
    }

    fn bind_grapple(&mut self, g: Grapple) {
        if self.fighters[g.attacker].character == super::CharacterId::Powerhouse {
            self.bind_high_throw(g);
            return;
        }
        let margin = if self.fighters[1 - g.attacker].character == super::CharacterId::Powerhouse {
            176.0
        } else {
            super::throw_motion::landing_margin()
        };
        let final_anchor = if g.direction > 0.0 {
            g.anchor.clamp(
                ARENA_LEFT + margin + LANDING_SEPARATION,
                ARENA_RIGHT - HOLD_SEPARATION,
            )
        } else {
            g.anchor.clamp(
                ARENA_LEFT + HOLD_SEPARATION,
                ARENA_RIGHT - margin - LANDING_SEPARATION,
            )
        };
        let progress = f32::from(g.age.saturating_sub(THROW_TECH_CHECKS))
            / f32::from(THROW_RELEASE_AGE - THROW_TECH_CHECKS);
        let (offset, height) =
            super::throw_motion::offset_for(g.age, self.fighters[1 - g.attacker].character);
        let separation = offset * g.direction;
        // Clamp the pair together so arena edges cannot pull the collar off the hand.
        let anchor = (g.anchor + (final_anchor - g.anchor) * progress.min(1.0)).clamp(
            ARENA_LEFT.max(ARENA_LEFT - separation),
            ARENA_RIGHT.min(ARENA_RIGHT - separation),
        );
        for index in 0..2 {
            let f = &mut self.fighters[index];
            let attacker = index == g.attacker;
            f.x = anchor + if attacker { 0.0 } else { separation };
            f.facing = if attacker { g.direction } else { -g.direction };
            f.y = if attacker { 0.0 } else { height };
            f.vx = 0.0;
            f.vy = 0.0;
            f.guarding = false;
            f.walking = false;
            f.crouching = false;
            f.taunt = 0;
            f.buffered_move = None;
            f.buffered_jump = 0;
            f.throw_pose = Some(if attacker {
                ThrowPose::Attacker(g.age)
            } else {
                ThrowPose::Victim(g.age)
            });
            f.throw_character = super::CharacterId::Striker;
        }
    }

    fn tech_throw(&mut self, direction: f32, attacker: usize) {
        self.clear_grapple();
        let x = (self.fighters[0].x + self.fighters[1].x) * 0.5;
        for index in 0..2 {
            let f = &mut self.fighters[index];
            f.attack = None;
            f.hit_confirmed = false;
            f.buffered_move = None;
            f.buffered_jump = 0;
            f.guarding = false;
            f.stun = 12;
            f.blockstun = false;
            f.vx = if index == attacker {
                -direction
            } else {
                direction
            } * 3.2;
        }
        self.events.push(Event::ThrowTech { x, direction });
    }

    pub(super) fn resolve_throws(&mut self) {
        if self.rules.round_seconds != 0 && self.time_left == 0 {
            self.clear_grapple();
            return;
        }
        if let Some(mut g) = self.grapple {
            let attacker = g.attacker;
            let victim = 1 - attacker;
            if self.fighters[attacker].stun > 0 || self.fighters.iter().any(|f| f.hp <= 0) {
                self.clear_grapple();
                self.fighters[victim].stun = 6;
                self.fighters[victim].throw_protection = 5;
                return;
            }
            g.age += 1;
            if g.age < THROW_TECH_CHECKS && self.fighters[victim].input.throw {
                self.tech_throw(g.direction, attacker);
                return;
            }
            self.bind_grapple(g);
            self.grapple = Some(g);
            let release_age = if self.fighters[attacker].character == super::CharacterId::Powerhouse
            {
                super::powerhouse_throw::HIGH_THROW_RELEASE_AGE
            } else {
                THROW_RELEASE_AGE
            };
            if g.age >= release_age {
                self.release_throw(g);
            }
            return;
        }
        let attempts = [self.throw_attempt(0), self.throw_attempt(1)];
        let distance = (self.fighters[0].x - self.fighters[1].x).abs();
        if distance > THROW_RANGE {
            return;
        }
        let valid = [
            attempts[0]
                && self.throw_eligible(1)
                && (self.fighters[1].x - self.fighters[0].x) * self.fighters[0].facing > 0.0,
            attempts[1]
                && self.throw_eligible(0)
                && (self.fighters[0].x - self.fighters[1].x) * self.fighters[1].facing > 0.0,
        ];
        if !valid[0] && !valid[1] {
            return;
        }
        let attacker = usize::from(!valid[0]);
        let direction = if self.fighters[1 - attacker].x >= self.fighters[attacker].x {
            1.0
        } else {
            -1.0
        };
        if (valid[0] && valid[1]) || self.fighters[1 - attacker].input.throw {
            self.tech_throw(direction, attacker);
            return;
        }
        let x = self.fighters[attacker].x;
        let anchor = if direction > 0.0 {
            x.clamp(ARENA_LEFT, ARENA_RIGHT - HOLD_SEPARATION)
        } else {
            x.clamp(ARENA_LEFT + HOLD_SEPARATION, ARENA_RIGHT)
        };
        let g = Grapple {
            attacker,
            direction,
            anchor,
            age: 0,
        };
        self.fighters[1 - attacker].attack = None;
        self.bind_grapple(g);
        self.grapple = Some(g);
        self.events.push(Event::ThrowCapture {
            attacker,
            direction,
        });
    }

    fn release_throw(&mut self, g: Grapple) {
        let attacker = g.attacker;
        let victim = 1 - attacker;
        self.clear_grapple();
        let target = &mut self.fighters[victim];
        let damage = Move::Throw.damage().min(target.hp);
        target.hp -= damage;
        target.stun = 45;
        target.knockdown = 45;
        target.blockstun = false;
        target.hit_kind = Some(Move::Throw);
        target.hit_flash = 10;
        target.animation_tick = 0;
        target.vx = 0.0;
        target.vy = 0.0;
        target.y = 0.0;
        let high = self.fighters[attacker].character == super::CharacterId::Powerhouse;
        self.fighters[attacker].facing = if high { g.direction } else { -g.direction };
        self.fighters[attacker].attack = Some(Attack {
            id: super::AttackId::from_move(Move::Throw, HitLevel::Mid),
            kind: Move::Throw,
            tick: 16,
            connected: true,
            confirmed_at: None,
            level: HitLevel::Mid,
        });
        self.fighters[attacker].hit_confirmed = false;
        self.combos[attacker] = Combo {
            last_attack: Some(super::AttackId::Throw),
            hits: 1,
            damage,
            active: false,
            display_ticks: COMBO_DISPLAY_TICKS,
        };
        self.combos[victim].active = false;
        self.events.push(Event::ThrowRelease {
            attacker,
            x: self.fighters[victim].x,
            y: 16.0,
            direction: if high { g.direction } else { -g.direction },
        });
        self.hitstop = self.hitstop.max(7);
    }
}
