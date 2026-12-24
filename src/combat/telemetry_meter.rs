use super::{AttackId, Match};

const MAX_PENDING_ORIGINS: usize = 32;

#[derive(Clone, Copy, Debug)]
pub(super) struct MeterOrigin {
    pub starting: f32,
    pub spent: f64,
    pub gained: f64,
    pub start_tick: u64,
    pub known: bool,
    id: AttackId,
}

#[derive(Clone, Debug, Default)]
pub(super) struct MeterOrigins {
    pending: [Vec<MeterOrigin>; 2],
}

impl MeterOrigins {
    pub fn start(&mut self, before: &Match, player: usize, id: AttackId) {
        let pending = &mut self.pending[player];
        if id.spec().meter_cost > 0.0 {
            for origin in pending.iter_mut() {
                origin.known = false;
            }
        }
        let overflow = pending.len() == MAX_PENDING_ORIGINS;
        if overflow {
            pending.remove(0);
            for origin in pending.iter_mut() {
                origin.known = false;
            }
        }
        pending.push(MeterOrigin {
            starting: before.fighters[player].energy,
            spent: 0.0,
            gained: 0.0,
            start_tick: before.tick,
            known: !overflow,
            id,
        });
    }

    pub fn contact(&mut self, player: usize, id: AttackId) -> Option<MeterOrigin> {
        let pending = &mut self.pending[player];
        let matches = pending.iter().filter(|origin| origin.id == id).count();
        if matches != 1 {
            for origin in pending.iter_mut() {
                origin.known = false;
            }
            return None;
        }
        let index = pending.iter().position(|origin| origin.id == id).unwrap();
        let result = pending.remove(index);
        // Another attack's contact gain cannot be attributed to this pending opener.
        for origin in pending.iter_mut() {
            origin.known = false;
        }
        Some(result)
    }

    pub fn advance(&mut self, after: &Match, player: usize, spent: f64, gain: f64) {
        for origin in &mut self.pending[player] {
            origin.spent += spent;
            origin.gained += gain;
        }
        self.pending[player].retain(|origin| {
            let active = after.fighters[player]
                .attack
                .is_some_and(|attack| attack.id == origin.id);
            active
                || (origin.id == AttackId::Solar
                    && after.projectiles.iter().any(|p| p.owner == player))
        });
    }
}
