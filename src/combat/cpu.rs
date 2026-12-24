use super::*;

impl Match {
    fn cpu_projectile_reaches(&self) -> bool {
        let me = &self.fighters[1];
        if me.character != CharacterId::Powerhouse {
            return true;
        }
        let direction = if self.fighters[0].x >= me.x {
            1.0
        } else {
            -1.0
        };
        let mut projectile = Projectile {
            owner: 1,
            x: me.x + direction * Projectile::SPAWN_OFFSET,
            y: Projectile::HEIGHT,
            direction,
            life: Projectile::POWERHOUSE_LIFE,
        };
        let first = projectile.hitbox();
        projectile.x += direction * Projectile::SPEED * f32::from(projectile.life);
        let last = projectile.hitbox();
        // The dumbbell must reach the observed body before its bounded flight expires.
        self.fighters[0].overlaps_hurtboxes(Box2 {
            x: first.x.min(last.x),
            w: first.w + (last.x - first.x).abs(),
            ..first
        })
    }

    fn cpu_reaches(&self, kind: Move) -> bool {
        let mut attacker = self.fighters[1].clone();
        attacker.facing = if self.fighters[0].x >= attacker.x {
            1.0
        } else {
            -1.0
        };
        attacker.guarding = false;
        attacker.guard_flash = 0;
        attacker.attack = Some(Attack {
            id: super::AttackId::from_move(kind, HitLevel::Mid),
            kind,
            tick: kind.startup() + 1,
            connected: false,
            confirmed_at: None,
            level: HitLevel::Mid,
        });
        attacker
            .hitbox()
            .is_some_and(|b| self.fighters[0].overlaps_hurtboxes(b))
    }

    pub fn cpu_input(&self) -> Input {
        self.cpu_input_with_difficulty(Difficulty::default())
    }

    pub fn cpu_input_with_difficulty(&self, difficulty: Difficulty) -> Input {
        if self.phase != Phase::Fighting {
            return Input::default();
        }
        let me = &self.fighters[1];
        let foe = &self.fighters[0];
        let distance = (foe.x - me.x).abs();
        let (period, defense, delay, reaction) = match difficulty {
            Difficulty::Easy => (240, 30, 18, 24),
            Difficulty::Normal => (180, 60, 6, 12),
            Difficulty::Hard => (180, 100, 2, 1),
        };
        let cycle = self.tick % period;
        let free = me.attack.is_none() && me.stun == 0 && me.knockdown == 0 && me.y == 0.0;
        let unsafe_recovery = foe.attack.is_some_and(|a| {
            a.tick > a.spec().startup + a.spec().active + delay
                && a.spec().total().saturating_sub(a.tick) > 2
        });
        if free && unsafe_recovery && self.tick.is_multiple_of(reaction) {
            let remaining = foe
                .attack
                .map_or(0, |a| a.spec().total().saturating_sub(a.tick));
            if difficulty == Difficulty::Hard
                && remaining > Move::Heavy.startup() + 1
                && self.cpu_reaches(Move::Heavy)
            {
                return Input {
                    heavy: true,
                    ..Input::default()
                };
            }
            if remaining > Move::Light.startup() + 1 && self.cpu_reaches(Move::Light) {
                return Input {
                    light: true,
                    ..Input::default()
                };
            }
            if remaining > Move::Kick.startup() + 1 && self.cpu_reaches(Move::Kick) {
                return Input {
                    kick: true,
                    ..Input::default()
                };
            }
        }
        let guard_read = match difficulty {
            Difficulty::Easy => None,
            Difficulty::Normal => Some((36, 24)),
            Difficulty::Hard => Some((24, 18)),
        };
        if let Some((observed, cadence)) = guard_read {
            let pressure = free
                && me.throw_pose.is_none()
                && me.taunt == 0
                && foe.guarded_ticks >= observed
                && foe.guarding
                && foe.y == 0.0
                && foe.stun == 0
                && foe.knockdown == 0
                && foe.throw_protection == 0
                && foe.throw_pose.is_none()
                && (110..170).contains(&cycle);
            if pressure {
                return Input {
                    left: distance > 56.0 && foe.x < me.x,
                    right: distance > 56.0 && foe.x > me.x,
                    throw: distance <= super::throws::THROW_RANGE
                        && self.tick.is_multiple_of(cadence),
                    ..Input::default()
                };
            }
        }
        let approaching = (foe.input.right && foe.x < me.x) || (foe.input.left && foe.x > me.x);
        if cycle < defense {
            let retreating = (me.input.right && foe.x < me.x) || (me.input.left && foe.x > me.x);
            let retreat_limit = if retreating { 185.0 } else { 155.0 };
            if distance < retreat_limit || (approaching && distance < 190.0) {
                let low = foe.attack.is_some_and(|a| a.level == HitLevel::Low)
                    || (foe.attack.is_none() && foe.crouching);
                return Input {
                    left: foe.x > me.x,
                    right: foe.x < me.x,
                    down: low,
                    ..Input::default()
                };
            }
            // A neutral spacing band prevents retreat and approach feeding back every tick.
            if distance <= 205.0 {
                return Input::default();
            }
        }
        let cadence = match difficulty {
            Difficulty::Easy | Difficulty::Normal => 2,
            Difficulty::Hard => 1,
        };
        let resting = difficulty == Difficulty::Easy && cycle >= 150;
        if resting {
            return Input::default();
        }
        Input {
            left: distance > 73.0 && foe.x < me.x,
            right: distance > 73.0 && foe.x > me.x,
            jump: difficulty == Difficulty::Hard && cycle == 155 && distance < 110.0,
            light: distance < 86.0 && self.tick.is_multiple_of(38 * cadence),
            heavy: distance < 115.0 && self.tick.is_multiple_of(83 * cadence),
            special: distance > 155.0
                && self.tick.is_multiple_of(159 * cadence)
                && self.cpu_projectile_reaches(),
            kick: distance < 100.0 && self.tick.is_multiple_of(61 * cadence),
            special2: difficulty == Difficulty::Hard
                && distance < 120.0
                && self.tick.is_multiple_of(241),
            ..Input::default()
        }
    }
}
