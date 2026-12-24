use super::*;

#[derive(Default)]
pub(super) struct Session {
    pub epoch: u32,
    pub revisions: [u32; 2],
    pub requested: bool,
    pub pending_request: bool,
    pub pending_next: Option<u32>,
    pub returned: bool,
    pub in_lobby: bool,
    pub deferred: Vec<Message>,
}

impl Online {
    pub fn postmatch_pending(&self) -> bool {
        self.session.requested
            || self.session.pending_request
            || self.session.pending_next.is_some()
    }

    pub fn take_returned_to_lobby(&mut self) -> bool {
        std::mem::take(&mut self.session.returned)
    }

    pub fn can_edit_lobby(&self) -> bool {
        self.has_transport()
            && self.hello_sent
            && !self.active
            && !self.postmatch_pending()
            && self
                .agreement
                .as_ref()
                .is_some_and(|agreement| agreement.remote.is_some() && !agreement.local_ready)
    }

    pub(super) fn confirmed_match_end(&self) -> bool {
        self.confirmed_game()
            .is_some_and(|game| matches!(game.phase, creator_fighter::Phase::MatchEnd { .. }))
    }

    fn near_match_end(&self) -> bool {
        self.game().is_some_and(|game| match game.phase {
            creator_fighter::Phase::MatchEnd { .. } => true,
            creator_fighter::Phase::RoundEnd {
                ticks,
                winner: Some(winner),
            } => {
                ticks
                    <= (creator_fighter::netcode::MAX_PREDICTION
                        + creator_fighter::netcode::INPUT_DELAY) as u16
                    && game.wins[winner] >= game.rules.wins_required
            }
            _ => false,
        })
    }

    pub fn request_lobby(&mut self) -> Result<(), String> {
        if self.session.in_lobby && !self.active || self.postmatch_pending() {
            return Ok(());
        }
        if !self.active || !self.confirmed_match_end() {
            return Err("Wait for the confirmed match result".into());
        }
        if self.local_player == 0 {
            self.start_next_lobby()
        } else {
            let frames = self
                .rollback
                .as_ref()
                .ok_or("Missing match")?
                .pending_packet();
            self.send(
                true,
                &Message::LobbyRequest {
                    epoch: self.session.epoch,
                    frames,
                },
            )?;
            self.session.requested = true;
            Ok(())
        }
    }

    fn start_next_lobby(&mut self) -> Result<(), String> {
        let epoch = self
            .session
            .epoch
            .checked_add(1)
            .ok_or("Match epoch exhausted")?;
        let frames = self
            .rollback
            .as_ref()
            .ok_or("Missing match")?
            .pending_packet();
        self.send(true, &Message::LobbyNext { epoch, frames })?;
        self.enter_lobby(epoch)
    }

    pub(super) fn receive_lobby_request(
        &mut self,
        _epoch: u32,
        frames: Vec<(u64, u16)>,
    ) -> Result<(), String> {
        if self.local_player != 0 {
            return Err("Only the host coordinates the next lobby".into());
        }
        if self.session.in_lobby && !self.active {
            return Ok(());
        }
        if !self.active || !self.near_match_end() {
            return Err("Lobby request arrived before the match result".into());
        }
        self.rollback
            .as_mut()
            .ok_or("Missing match")?
            .receive(&frames)?;
        if !self.near_match_end() {
            return Err("Lobby request does not match the confirmed result".into());
        }
        self.session.pending_request = true;
        Ok(())
    }

    pub(super) fn receive_lobby_next(
        &mut self,
        epoch: u32,
        frames: Vec<(u64, u16)>,
    ) -> Result<(), String> {
        if self.local_player != 1 {
            return Err("Only the host may advance the match epoch".into());
        }
        if epoch == self.session.epoch {
            return Ok(());
        }
        if self.session.epoch.checked_add(1) != Some(epoch) {
            return Err("Invalid next match epoch".into());
        }
        if !self.active || !self.near_match_end() {
            return Err("Next lobby arrived before the match result".into());
        }
        self.rollback
            .as_mut()
            .ok_or("Missing match")?
            .receive(&frames)?;
        if !self.near_match_end() {
            return Err("Next lobby does not match the confirmed result".into());
        }
        self.session.pending_next = Some(epoch);
        Ok(())
    }

    pub(super) fn progress_lobby(&mut self) -> Result<(), String> {
        if !self.confirmed_match_end() {
            return Ok(());
        }
        if let Some(epoch) = self.session.pending_next {
            self.enter_lobby(epoch)?;
        } else if self.local_player == 0 && self.session.pending_request {
            self.start_next_lobby()?;
        }
        Ok(())
    }

    fn enter_lobby(&mut self, epoch: u32) -> Result<(), String> {
        let rules = self
            .agreement
            .as_ref()
            .ok_or("Missing player agreement")?
            .rules();
        let characters = self.agreement.as_ref().unwrap().characters();
        let rollback = Rollback::with_fighters(self.local_player, rules, characters)?;
        self.agreement.as_mut().unwrap().reset_ready();
        self.rollback = Some(rollback);
        self.active = false;
        self.started = false;
        self.waiting = false;
        self.menu_choice = 0;
        self.remote_checks.clear();
        self.last_check = None;
        self.status = "online.ready_prompt";
        self.session.epoch = epoch;
        self.session.revisions = [0, 0];
        self.session.requested = false;
        self.session.pending_request = false;
        self.session.pending_next = None;
        self.session.in_lobby = true;
        self.session.returned = true;
        let deferred = std::mem::take(&mut self.session.deferred);
        for message in deferred {
            self.receive_message(message, self.last_poll)?;
        }
        Ok(())
    }

    pub fn update_offer(
        &mut self,
        preferences: &crate::profile::PlayerSettings,
    ) -> Result<(), String> {
        if !self.can_edit_lobby() {
            return Err("Player selections are locked until the next lobby".into());
        }
        let offer = PlayerOffer::from_profile(&preferences.clone().normalized());
        offer.validate()?;
        if self
            .agreement
            .as_ref()
            .is_some_and(|agreement| agreement.local == offer)
        {
            return Ok(());
        }
        let revision = self.session.revisions[self.local_player]
            .checked_add(1)
            .ok_or("Player offer revision exhausted")?;
        self.send(
            true,
            &Message::Offer {
                epoch: self.session.epoch,
                revision,
                player: offer.clone(),
            },
        )?;
        self.agreement
            .as_mut()
            .ok_or("Missing player agreement")?
            .update_local(offer.clone())?;
        self.offer = offer;
        self.session.revisions[self.local_player] = revision;
        self.reset_lobby_match()
    }

    pub(super) fn receive_offer_update(
        &mut self,
        revision: u32,
        offer: PlayerOffer,
    ) -> Result<(), String> {
        if self.active {
            return Err("Player offer cannot change during a match".into());
        }
        let remote = 1 - self.local_player;
        let current = self.session.revisions[remote];
        if revision < current {
            return Ok(());
        }
        if revision == current {
            return if self
                .agreement
                .as_ref()
                .and_then(|agreement| agreement.remote.as_ref())
                == Some(&offer)
            {
                Ok(())
            } else {
                Err("Conflicting player offer revision".into())
            };
        }
        if current.checked_add(1) != Some(revision) {
            return Err("Future player offer revision".into());
        }
        self.agreement
            .as_mut()
            .ok_or("Missing player agreement")?
            .update_remote(offer)?;
        self.session.revisions[remote] = revision;
        self.reset_lobby_match()
    }

    fn reset_lobby_match(&mut self) -> Result<(), String> {
        let characters = self
            .agreement
            .as_ref()
            .ok_or("Missing player agreement")?
            .characters();
        self.rollback = Some(Rollback::with_fighters(
            self.local_player,
            self.match_rules(),
            characters,
        )?);
        self.remote_checks.clear();
        self.last_check = None;
        self.waiting = false;
        Ok(())
    }
}
