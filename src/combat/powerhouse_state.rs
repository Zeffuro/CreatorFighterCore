use super::{CharacterId, Match, ThrowPose};

impl Match {
    pub(super) fn discard_interrupted_dumbbells(&mut self) {
        self.projectiles.retain(|projectile| {
            let owner = &self.fighters[projectile.owner];
            owner.character != CharacterId::Powerhouse
                || (owner.stun == 0
                    && owner.hp > 0
                    && owner.knockdown == 0
                    && !matches!(owner.throw_pose, Some(ThrowPose::Victim(_))))
        });
    }

    pub(super) fn refresh_equipment(&mut self) {
        for (index, fighter) in self.fighters.iter_mut().enumerate() {
            fighter.dumbbell_out = fighter.character == CharacterId::Powerhouse
                && self
                    .projectiles
                    .iter()
                    .any(|projectile| projectile.owner == index);
        }
    }
}
