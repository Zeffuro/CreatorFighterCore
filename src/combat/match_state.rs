use super::{fighter::Fighter, types::*, AttackId, CharacterId, ComboScaling, MatchRules};

#[derive(Clone, Debug, PartialEq)]
pub struct Match {
    pub rules: MatchRules,
    pub combo_scaling: ComboScaling,
    pub fighters: [Fighter; 2],
    pub projectiles: Vec<Projectile>,
    pub grapple: Option<Grapple>,
    pub phase: Phase,
    pub wins: [u8; 2],
    pub round: u16,
    pub time_left: u32,
    pub tick: u64,
    pub hitstop: u16,
    pub ko_slowdown: u16,
    ko_physics_interval: u16,
    pub events: Vec<Event>,
    pub combos: [Combo; 2],
}

impl Default for Match {
    fn default() -> Self {
        Self::new()
    }
}
impl Match {
    pub const ROUND_RESULT_TICKS: u16 = 180;
    pub const MATCH_RESULT_TICKS: u16 = 120;

    pub fn new() -> Self {
        Self::with_rules(MatchRules::default())
    }
    pub fn with_rules(rules: MatchRules) -> Self {
        Self::with_fighters(rules, [CharacterId::Striker; 2])
    }
    pub fn with_fighters(rules: MatchRules, characters: [CharacterId; 2]) -> Self {
        let rules = rules.normalized();
        let mut game = Self {
            rules,
            combo_scaling: ComboScaling::Baseline,
            fighters: [Fighter::new(352.0, 1.0), Fighter::new(672.0, -1.0)],
            projectiles: vec![],
            grapple: None,
            phase: Phase::Intro(90),
            wins: [0, 0],
            round: 1,
            time_left: rules.timer_ticks(),
            tick: 0,
            hitstop: 0,
            ko_slowdown: 0,
            ko_physics_interval: 1,
            events: vec![],
            combos: [Combo::default(); 2],
        };
        for (fighter, character) in game.fighters.iter_mut().zip(characters) {
            fighter.character = character;
        }
        game
    }
    fn next_round(&mut self) {
        let characters = self.fighters.each_ref().map(|fighter| fighter.character);
        self.fighters = [Fighter::new(352.0, 1.0), Fighter::new(672.0, -1.0)];
        for (fighter, character) in self.fighters.iter_mut().zip(characters) {
            fighter.character = character;
        }
        self.clear_grapple();
        self.projectiles.clear();
        self.combos = [Combo::default(); 2];
        self.time_left = self.rules.timer_ticks();
        self.hitstop = 0;
        self.ko_slowdown = 0;
        self.ko_physics_interval = 1;
        self.phase = Phase::Intro(75);
        self.round += 1;
    }
    fn finish_round(&mut self) {
        self.clear_grapple();
        let a = self.fighters[0].hp;
        let b = self.fighters[1].hp;
        let winner = if a == b {
            None
        } else if a > b {
            Some(0)
        } else {
            Some(1)
        };
        if let Some(i) = winner {
            self.wins[i] += 1;
        }
        let match_end = winner.is_some_and(|i| self.wins[i] >= self.rules.wins_required);
        if a == 0 || b == 0 {
            self.hitstop = self.hitstop.max(if match_end { 12 } else { 10 });
            self.ko_slowdown = if match_end { 60 } else { 36 };
            self.ko_physics_interval = if match_end { 3 } else { 2 };
            self.events.push(Event::Knockout { match_end });
        }
        self.phase = Phase::RoundEnd {
            ticks: if match_end {
                Self::MATCH_RESULT_TICKS
            } else {
                Self::ROUND_RESULT_TICKS
            },
            winner,
        };
        for combo in &mut self.combos {
            combo.active = false;
        }
        for fighter in &mut self.fighters {
            fighter.attack = None;
            fighter.hit_confirmed = false;
            fighter.buffered_move = None;
            fighter.buffered_jump = 0;
            fighter.jump_direction_latch = 0;
            fighter.guarding = false;
            fighter.guarded_ticks = 0;
            fighter.walking = false;
            fighter.crouching = false;
            fighter.taunt = 0;
            fighter.input = Input::default();
            fighter.animation_tick = 0;
            fighter.dumbbell_out = false;
        }
        self.projectiles.clear();
        self.events.push(Event::RoundOver);
    }
    fn settle_result(&mut self) {
        if self.hitstop > 0 {
            self.hitstop -= 1;
            return;
        }
        let update_physics = self.ko_slowdown.is_multiple_of(self.ko_physics_interval);
        self.ko_slowdown = self.ko_slowdown.saturating_sub(1);
        if !update_physics {
            return;
        }
        for fighter in &mut self.fighters {
            fighter.animation_tick = fighter.animation_tick.saturating_add(1);
            fighter.stun = fighter.stun.saturating_sub(1);
            fighter.knockdown = fighter.knockdown.saturating_sub(1);
            fighter.guard_flash = fighter.guard_flash.saturating_sub(1);
            fighter.hit_flash = fighter.hit_flash.saturating_sub(1);
            fighter.landing = fighter.landing.saturating_sub(1);
            fighter.x = (fighter.x + fighter.vx).clamp(ARENA_LEFT, ARENA_RIGHT);
            if fighter.y > 0.0 || fighter.vy > 0.0 {
                fighter.y += fighter.vy;
                fighter.vy -= 0.38;
                if fighter.y <= 0.0 {
                    fighter.y = 0.0;
                    fighter.vy = 0.0;
                    fighter.vx = 0.0;
                    fighter.landing = 6;
                }
            } else {
                fighter.vx *= 0.84;
                if fighter.vx.abs() < 0.01 {
                    fighter.vx = 0.0;
                }
            }
        }
    }
    pub fn step(&mut self, inputs: [Input; 2]) {
        let inputs = inputs.map(Input::normalized);
        self.events.clear();
        self.tick += 1;
        for combo in &mut self.combos {
            if !combo.active {
                combo.display_ticks = combo.display_ticks.saturating_sub(1);
            }
        }
        match self.phase {
            Phase::Intro(n) => {
                for fighter in &mut self.fighters {
                    if fighter.character == CharacterId::Powerhouse {
                        fighter.animation_tick = if n <= 1 {
                            0
                        } else {
                            fighter.animation_tick.saturating_add(1)
                        };
                    }
                }
                self.phase = if n <= 1 {
                    Phase::Fighting
                } else {
                    Phase::Intro(n - 1)
                };
                return;
            }
            Phase::RoundEnd { ticks, winner } => {
                self.settle_result();
                if ticks > 1 {
                    self.phase = Phase::RoundEnd {
                        ticks: ticks - 1,
                        winner,
                    };
                } else if let Some(i) = self
                    .wins
                    .iter()
                    .position(|&w| w >= self.rules.wins_required)
                {
                    self.phase = Phase::MatchEnd { winner: i };
                } else {
                    self.next_round();
                }
                return;
            }
            Phase::MatchEnd { .. } => {
                self.settle_result();
                return;
            }
            Phase::Fighting => {}
        }
        self.refresh_equipment();
        for (fighter, input) in self.fighters.iter_mut().zip(inputs) {
            fighter.buffer_input(input);
        }
        for i in 0..2 {
            self.fighters[i].update_guard(self.fighters[1 - i].x);
        }
        // Render time and gameplay time are separate. Hitstop freezes the latter.
        if self.hitstop > 0 {
            self.hitstop -= 1;
            return;
        }
        if self.rules.round_seconds != 0 {
            self.time_left = self.time_left.saturating_sub(1);
        }
        let mut wall_recoil = [0.0; 2];
        let previous_attacks = self.fighters.each_ref().map(|fighter| fighter.attack);
        for (i, recoil) in wall_recoil.iter_mut().enumerate() {
            if self.grapple.is_some() {
                continue;
            }
            let other_x = self.fighters[1 - i].x;
            let f = &mut self.fighters[i];
            *recoil = if f.stun > 0 && f.y == 0.0 {
                let next_x = f.x + f.vx;
                next_x - next_x.clamp(ARENA_LEFT, ARENA_RIGHT)
            } else {
                0.0
            };
            let was_taunting = f.taunt > 0;
            let event_start = self.events.len();
            f.advance(other_x, &mut self.events);
            if self.events[event_start..]
                .iter()
                .any(|e| matches!(e, Event::Swing(_)))
            {
                if let Some(attack) = f.attack {
                    self.events.push(Event::AttackStarted {
                        player: i,
                        id: attack.id,
                    });
                }
            }
            if !was_taunting && f.taunt > 0 {
                self.events.push(Event::Taunt { player: i });
            }
            if let Some(mut a) = f.attack {
                a.tick += 1;
                f.follow_through_motion(a);
                if a.kind == Move::Solar
                    && a.tick == a.kind.startup() + 1
                    && (f.character != CharacterId::Powerhouse
                        || !self.projectiles.iter().any(|p| p.owner == i))
                {
                    self.projectiles.push(Projectile {
                        owner: i,
                        x: f.x + Projectile::SPAWN_OFFSET * f.facing,
                        y: f.y + Projectile::HEIGHT,
                        direction: f.facing,
                        life: if f.character == CharacterId::Powerhouse {
                            Projectile::POWERHOUSE_LIFE
                        } else {
                            ((ARENA_RIGHT - ARENA_LEFT + 192.0) / Projectile::SPEED).ceil() as u16
                        },
                    });
                    f.dumbbell_out = f.character == CharacterId::Powerhouse;
                    self.events.push(if f.character == CharacterId::Powerhouse {
                        Event::DumbbellThrown { player: i }
                    } else {
                        Event::Shot
                    });
                }
                f.attack = if a.tick >= a.spec().total() {
                    None
                } else {
                    Some(a)
                };
            }
        }
        self.support_confirmed_conversions(previous_attacks);
        // Both fighters must finish moving before testing recoil eligibility.
        for (i, wall_push) in wall_recoil.into_iter().enumerate() {
            if wall_push != 0.0 && self.fighters[1 - i].y == 0.0 {
                let attacker = &mut self.fighters[1 - i];
                attacker.x = (attacker.x - wall_push).clamp(ARENA_LEFT, ARENA_RIGHT);
            }
        }
        for owner in 0..2 {
            let victim = &self.fighters[1 - owner];
            if victim.stun == 0 || victim.blockstun {
                self.combos[owner].active = false;
            }
        }
        // Pushboxes prevent standing fighters passing through each other.
        if self.grapple.is_none()
            && self.fighters[0]
                .pushbox()
                .overlaps(self.fighters[1].pushbox())
        {
            let delta = self.fighters[1].x - self.fighters[0].x;
            let gap = delta.abs();
            if gap < 48.0 {
                let sign = if delta >= 0.0 { 1.0 } else { -1.0 };
                let push = (48.0 - gap) * 0.5;
                self.fighters[0].x =
                    (self.fighters[0].x - push * sign).clamp(ARENA_LEFT, ARENA_RIGHT);
                self.fighters[1].x =
                    (self.fighters[1].x + push * sign).clamp(ARENA_LEFT, ARENA_RIGHT);
                // Redistribute any unfulfilled separation at an arena boundary.
                let gap = (self.fighters[1].x - self.fighters[0].x).abs();
                if gap < 48.0 {
                    if self.fighters[0].x == ARENA_LEFT || self.fighters[0].x == ARENA_RIGHT {
                        self.fighters[1].x =
                            (self.fighters[0].x + 48.0 * sign).clamp(ARENA_LEFT, ARENA_RIGHT);
                    } else {
                        self.fighters[0].x =
                            (self.fighters[1].x - 48.0 * sign).clamp(ARENA_LEFT, ARENA_RIGHT);
                    }
                }
            }
        }
        for i in 0..2 {
            self.fighters[i].update_guard(self.fighters[1 - i].x);
        }
        for fighter in &mut self.fighters {
            fighter.guarded_ticks = if fighter.guarding {
                fighter.guarded_ticks.saturating_add(1)
            } else {
                0
            };
        }
        // Snapshot both melee contacts before resolving damage, so trades work.
        let mut contacts = vec![];
        for i in 0..2 {
            if let (Some(a), Some(hitbox)) = (self.fighters[i].attack, self.fighters[i].hitbox()) {
                if !a.connected
                    && !matches!(self.fighters[1 - i].throw_pose, Some(ThrowPose::Victim(_)))
                    && self.fighters[1 - i].knockdown == 0
                    && self.fighters[1 - i].overlaps_hurtboxes(hitbox)
                {
                    contacts.push((
                        i,
                        a.id,
                        a.level,
                        self.fighters[i].x,
                        self.fighters[1 - i].contact_point(
                            hitbox,
                            if self.fighters[1 - i].x >= self.fighters[i].x {
                                1.0
                            } else {
                                -1.0
                            },
                        ),
                    ));
                    if let Some(attack) = self.fighters[i].attack.as_mut() {
                        attack.connected = true;
                    }
                }
            }
        }
        for (owner, id, level, source_x, point) in contacts {
            self.resolve_contact(owner, id, level, source_x, point);
        }
        let projectile_owners = self.fighters.each_ref().map(|owner| {
            owner.character != CharacterId::Powerhouse
                || (owner.stun == 0 && owner.hp > 0 && owner.knockdown == 0)
        });
        let mut surviving = Vec::new();
        for mut p in std::mem::take(&mut self.projectiles) {
            if !projectile_owners[p.owner] {
                continue;
            }
            p.x += p.direction * Projectile::SPEED;
            p.life = p.life.saturating_sub(1);
            let box2 = p.hitbox();
            if !matches!(
                self.fighters[1 - p.owner].throw_pose,
                Some(ThrowPose::Victim(_))
            ) && self.fighters[1 - p.owner].knockdown == 0
                && self.fighters[1 - p.owner].overlaps_hurtboxes(box2)
            {
                // Direction of travel defines which side the projectile hits from.
                self.resolve_contact(
                    p.owner,
                    AttackId::Solar,
                    HitLevel::Mid,
                    p.x - p.direction * 40.0,
                    self.fighters[1 - p.owner].contact_point(box2, p.direction),
                );
            } else if p.life > 0 && p.x > ARENA_LEFT - 96.0 && p.x < ARENA_RIGHT + 96.0 {
                surviving.push(p);
            }
        }
        self.projectiles = surviving;
        self.resolve_throws();
        self.discard_interrupted_dumbbells();
        self.refresh_equipment();
        for owner in 0..2 {
            if self.fighters[owner].stun > 0 {
                self.combos[owner].active = false;
            }
        }
        if (self.rules.round_seconds != 0 && self.time_left == 0)
            || self.fighters.iter().any(|f| f.hp <= 0)
        {
            self.finish_round();
        }
    }
    #[cfg(test)]
    pub(super) fn resolve_hit(&mut self, owner: usize, kind: Move, level: HitLevel, source_x: f32) {
        self.resolve_contact(
            owner,
            AttackId::from_move(kind, level),
            level,
            source_x,
            None,
        );
    }
    fn resolve_contact(
        &mut self,
        owner: usize,
        id: AttackId,
        level: HitLevel,
        source_x: f32,
        point: Option<(f32, f32)>,
    ) {
        let kind = id.move_kind();
        let spec = id.spec();
        let target = 1 - owner;
        if self.fighters[target].knockdown > 0 {
            return;
        }
        let blocked = self.fighters[target].can_guard(level, source_x);
        let continuing = self.combos[owner].active
            && self.fighters[target].stun > 0
            && !self.fighters[target].blockstun;
        let hit = if continuing {
            self.combos[owner].hits + 1
        } else {
            1
        };
        let previous_contact = (continuing && self.fighters[target].y == 0.0)
            .then_some(self.combos[owner].last_attack)
            .flatten();
        let damage = if blocked {
            if kind == Move::Solar {
                18.min((self.fighters[target].hp - 1).max(0))
            } else {
                0
            }
        } else {
            self.combo_scaling
                .damage(spec.damage, hit)
                .min(self.fighters[target].hp)
        };
        self.combos[target].active = false;
        if blocked {
            self.combos[owner].active = false;
        } else {
            let combo = &mut self.combos[owner];
            if !continuing {
                *combo = Combo::default();
            }
            combo.hits += 1;
            combo.damage += damage;
            combo.active = true;
            combo.display_ticks = COMBO_DISPLAY_TICKS;
            combo.last_attack = Some(id);
        }
        if let Some(attack) = self.fighters[owner]
            .attack
            .as_mut()
            .filter(|a| a.kind == kind)
        {
            attack.confirmed_at = (!blocked).then_some(attack.tick);
            self.fighters[owner].hit_confirmed = !blocked;
        }
        let character = self.fighters[owner].character;
        let victim = &mut self.fighters[target];
        let direction = if victim.x >= source_x { 1.0 } else { -1.0 };
        victim.hp = (victim.hp - damage).max(0);
        victim.attack = None;
        victim.hit_confirmed = false;
        victim.hit_kind = (!blocked).then_some(kind);
        victim.buffered_move = None;
        victim.buffered_jump = 0;
        victim.jump_direction_latch = 0;
        victim.guarding = blocked;
        victim.animation_tick = 0;
        victim.taunt = 0;
        victim.stun = if blocked {
            spec.blockstun
        } else {
            spec.hitstun
        };
        victim.blockstun = blocked;
        if !blocked && kind == Move::SolarClub {
            victim.knockdown = 63;
            victim.stun = 63;
        }
        victim.vx = direction
            * if blocked {
                if kind == Move::Solar {
                    3.6
                } else {
                    1.3
                }
            } else if kind == Move::SolarClub {
                10.5
            } else if kind == Move::Heavy {
                8.4
            } else if kind == Move::Light {
                2.5
            } else {
                5.0
            };
        if !blocked {
            victim.vx =
                super::conversions::hit_pushback(character, previous_contact, id, victim.vx);
        }
        if !blocked && kind == Move::SolarClub {
            victim.vy = 6.8;
            victim.y = victim.y.max(0.01);
        }
        if blocked {
            victim.guard_flash = 10;
            victim.hit_flash = 0;
        } else {
            victim.hit_flash = 10;
            victim.guard_flash = 0;
        }
        self.events.push(Event::Hit {
            attacker: owner,
            attack_id: id,
            damage,
            combo_hit: if blocked { 0 } else { hit },
            x: point.map_or(victim.x - direction * 15.0, |p| p.0),
            y: point.map_or(victim.y + 85.0, |p| p.1),
            blocked,
            kind,
            direction,
        });
        self.hitstop = self.hitstop.max(if blocked {
            spec.hitstop_block
        } else {
            spec.hitstop_hit
        });
        self.fighters[owner].energy =
            (self.fighters[owner].energy + if blocked { 2.0 } else { 8.0 }).min(MAX_METER);
    }
}
