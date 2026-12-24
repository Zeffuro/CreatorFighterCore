use creator_fighter::MatchRules;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

use crate::profile::{sanitize_name, PlayerSettings, PLAYABLE_FIGHTERS};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PlayerOffer {
    pub name: String,
    pub fighter: String,
    pub settings: MatchRules,
    pub stage: String,
}

impl Default for PlayerOffer {
    fn default() -> Self {
        Self {
            name: String::new(),
            fighter: "striker".into(),
            settings: MatchRules::default(),
            stage: "arena-one".into(),
        }
    }
}

impl PlayerOffer {
    pub fn from_profile(profile: &PlayerSettings) -> Self {
        Self {
            name: profile.names[0].clone(),
            fighter: profile.fighters[0].clone(),
            settings: profile.rules,
            stage: profile.stage.clone(),
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if sanitize_name(&self.name) != self.name {
            return Err("player name is not canonical".into());
        }
        if !PLAYABLE_FIGHTERS.contains(&self.fighter.as_str()) {
            return Err("unsupported fighter".into());
        }
        self.settings.validate()?;
        validate_stage(&self.stage)
    }
}

pub(super) fn stage_catalog() -> &'static creator_fighter::stages::StageCatalog {
    static CATALOG: OnceLock<creator_fighter::stages::StageCatalog> = OnceLock::new();
    CATALOG.get_or_init(creator_fighter::stages::StageCatalog::default)
}

fn validate_stage(stage: &str) -> Result<(), String> {
    if stage_catalog().stages.iter().any(|known| known.id == stage) {
        Ok(())
    } else {
        Err("unsupported stage; both players need the same built-in stage catalog".into())
    }
}

pub(super) struct Agreement {
    pub local: PlayerOffer,
    pub remote: Option<PlayerOffer>,
    pub local_ready: bool,
    pub remote_ready: bool,
    local_player: usize,
}

impl Agreement {
    pub fn reset_ready(&mut self) {
        self.local_ready = false;
        self.remote_ready = false;
    }

    pub fn update_local(&mut self, offer: PlayerOffer) -> Result<(), String> {
        offer.validate()?;
        self.local = offer;
        self.reset_ready();
        Ok(())
    }

    pub fn update_remote(&mut self, offer: PlayerOffer) -> Result<(), String> {
        if self.remote.is_none() {
            return Err("Missing player offer".into());
        }
        offer.validate()?;
        self.remote = Some(offer);
        self.reset_ready();
        Ok(())
    }
    pub fn new(local: PlayerOffer, local_player: usize) -> Self {
        Self {
            local,
            remote: None,
            local_ready: false,
            remote_ready: false,
            local_player,
        }
    }

    pub fn receive_offer(&mut self, offer: PlayerOffer) -> Result<(), String> {
        if self.remote.is_some() {
            return Err("player offer was already received".into());
        }
        offer.validate()?;
        self.remote = Some(offer);
        Ok(())
    }

    pub fn rules(&self) -> MatchRules {
        if self.local_player == 0 {
            self.local.settings
        } else {
            self.remote
                .as_ref()
                .map_or(self.local.settings, |offer| offer.settings)
        }
    }

    pub fn accept_local(&mut self) -> Result<MatchRules, String> {
        if self.remote.is_none() {
            return Err("waiting for the other player's offer".into());
        }
        if self.local_ready {
            return Err("local player is already ready".into());
        }
        let rules = self.rules();
        rules.validate()?;
        self.local.validate()?;
        validate_stage(self.stage_id())?;
        self.local_ready = true;
        Ok(rules)
    }

    pub fn accept_remote(&mut self, rules: MatchRules, stage: &str) -> Result<(), String> {
        if self.remote.is_none() {
            return Err("ready arrived before the player offer".into());
        }
        if self.remote_ready {
            return Err("remote player is already ready".into());
        }
        rules.validate()?;
        if rules != self.rules() {
            return Err("ready settings do not match the host's settings".into());
        }
        validate_stage(stage)?;
        if stage != self.stage_id() {
            return Err("ready stage does not match the host's stage".into());
        }
        self.remote_ready = true;
        Ok(())
    }

    pub fn both_ready(&self) -> bool {
        self.remote.is_some() && self.local_ready && self.remote_ready
    }

    pub fn names(&self) -> [String; 2] {
        self.ordered(|offer| &offer.name)
    }

    pub fn fighters(&self) -> [String; 2] {
        self.ordered(|offer| &offer.fighter)
    }

    pub fn characters(&self) -> [creator_fighter::CharacterId; 2] {
        self.fighters().map(|id| {
            creator_fighter::CharacterId::from_id(&id)
                .unwrap_or(creator_fighter::CharacterId::Striker)
        })
    }

    pub fn accept_remote_fighters(
        &mut self,
        rules: MatchRules,
        stage: &str,
        fighters: &[String; 2],
    ) -> Result<(), String> {
        if *fighters != self.fighters() {
            return Err("ready fighters do not match the ordered player offers".into());
        }
        self.accept_remote(rules, stage)
    }

    pub fn stage_id(&self) -> &str {
        if self.local_player == 0 {
            &self.local.stage
        } else {
            self.remote
                .as_ref()
                .map_or(&self.local.stage, |offer| &offer.stage)
        }
    }

    fn ordered(&self, field: impl Fn(&PlayerOffer) -> &String) -> [String; 2] {
        let mut values = [String::new(), String::new()];
        values[self.local_player] = field(&self.local).clone();
        if let Some(remote) = &self.remote {
            values[1 - self.local_player] = field(remote).clone();
        }
        values
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer(name: &str, seconds: u16, wins: u8) -> PlayerOffer {
        PlayerOffer {
            name: name.into(),
            settings: MatchRules {
                round_seconds: seconds,
                wins_required: wins,
            },
            ..PlayerOffer::default()
        }
    }

    #[test]
    fn host_rules_win_for_both_roles_and_ready_requires_both_players() {
        let mut host = offer("Host", 120, 3);
        host.stage = "arena-two".into();
        let guest = offer("Guest", 30, 1);
        for role in 0..2 {
            let (local, remote) = if role == 0 {
                (host.clone(), guest.clone())
            } else {
                (guest.clone(), host.clone())
            };
            let mut agreement = Agreement::new(local, role);
            assert!(!agreement.both_ready());
            agreement.receive_offer(remote).unwrap();
            assert_eq!(agreement.rules(), host.settings);
            assert_eq!(agreement.stage_id(), host.stage);
            assert_eq!(
                agreement.local.stage,
                if role == 0 { "arena-two" } else { "arena-one" }
            );
            assert_eq!(agreement.names(), ["Host", "Guest"]);
            assert_eq!(agreement.fighters(), ["striker", "striker"]);
            if role == 0 {
                assert_eq!(agreement.accept_local().unwrap(), host.settings);
                assert!(!agreement.both_ready());
                agreement.accept_remote(host.settings, &host.stage).unwrap();
            } else {
                agreement.accept_remote(host.settings, &host.stage).unwrap();
                assert!(!agreement.both_ready());
                assert_eq!(agreement.accept_local().unwrap(), host.settings);
            }
            assert!(agreement.both_ready());
        }
    }

    #[test]
    fn readiness_rejects_early_duplicate_and_mismatched_messages() {
        let local = offer("Host", 0, 2);
        let remote = offer("Guest", 60, 1);
        let mut agreement = Agreement::new(local.clone(), 0);
        assert!(agreement.accept_local().is_err());
        assert!(agreement
            .accept_remote(local.settings, &local.stage)
            .is_err());
        assert!(!agreement.local_ready && !agreement.remote_ready);
        agreement.receive_offer(remote.clone()).unwrap();
        assert!(agreement.receive_offer(remote).is_err());
        assert!(agreement
            .accept_remote(MatchRules::default(), &local.stage)
            .is_err());
        for stage in ["retired-arena", "unknown-stage", "ARENA-ONE", " arena-one"] {
            assert!(agreement.accept_remote(local.settings, stage).is_err());
            assert!(!agreement.remote_ready);
            assert!(!agreement.local_ready);
            assert_eq!(agreement.stage_id(), local.stage);
        }
        assert!(agreement
            .accept_remote(
                MatchRules {
                    round_seconds: 15,
                    wins_required: 2
                },
                &local.stage
            )
            .is_err());
        assert!(agreement
            .accept_remote(
                MatchRules {
                    round_seconds: 99,
                    wins_required: 2
                },
                &local.stage
            )
            .is_err());
        assert!(!agreement.remote_ready);
        agreement
            .accept_remote(local.settings, &local.stage)
            .unwrap();
        assert!(agreement
            .accept_remote(local.settings, &local.stage)
            .is_err());
        agreement.accept_local().unwrap();
        assert!(agreement.accept_local().is_err());
        assert!(agreement.both_ready());
    }

    #[test]
    fn invalid_offers_are_rejected_without_poisoning_agreement() {
        let mut agreement = Agreement::new(PlayerOffer::default(), 0);
        for name in [
            " leading",
            "two  spaces",
            "line\nbreak",
            "emoji😀",
            "abcdefghijklmnopq",
        ] {
            assert!(agreement.receive_offer(offer(name, 60, 2)).is_err());
            assert!(agreement.remote.is_none());
        }
        let mut invalid = offer("Guest", 60, 2);
        invalid.fighter = "unsupported".into();
        assert!(agreement.receive_offer(invalid).is_err());
        assert!(agreement.receive_offer(offer("Guest", 45, 2)).is_err());
        assert!(agreement.receive_offer(offer("Guest", 99, 2)).is_err());
        assert!(agreement.receive_offer(offer("Guest", 60, 0)).is_err());
        for stage in [
            "",
            "unknown-stage",
            "ARENA-ONE",
            " arena-one",
            "../arena-one",
        ] {
            let mut invalid = offer("Guest", 60, 2);
            invalid.stage = stage.into();
            assert!(agreement
                .receive_offer(invalid)
                .unwrap_err()
                .contains("unsupported stage"));
            assert!(agreement.remote.is_none());
        }
        assert!(agreement.remote.is_none());
        agreement.receive_offer(offer("René", 60, 2)).unwrap();
        assert_eq!(agreement.names(), ["", "René"]);
    }

    #[test]
    fn new_agreement_clears_readiness_and_metadata_after_leaving() {
        let local = offer("Local", 60, 2);
        let mut old = Agreement::new(local.clone(), 1);
        old.receive_offer(offer("Old host", 30, 3)).unwrap();
        old.accept_local().unwrap();
        old.accept_remote(old.rules(), "arena-one").unwrap();
        assert!(old.both_ready());
        let fresh = Agreement::new(local.clone(), 1);
        assert!(fresh.remote.is_none());
        assert!(!fresh.local_ready && !fresh.remote_ready && !fresh.both_ready());
        assert_eq!(fresh.rules(), local.settings);
        assert_eq!(fresh.names(), ["", "Local"]);
    }

    #[test]
    fn offer_wire_format_rejects_unknown_metadata() {
        let offer = PlayerOffer::default();
        let encoded = serde_json::to_value(&offer).unwrap();
        assert_eq!(
            serde_json::from_value::<PlayerOffer>(encoded.clone()).unwrap(),
            offer
        );
        let mut unknown = encoded;
        unknown["extra"] = true.into();
        assert!(serde_json::from_value::<PlayerOffer>(unknown).is_err());
        let mut missing = serde_json::to_value(&offer).unwrap();
        missing.as_object_mut().unwrap().remove("stage");
        assert!(serde_json::from_value::<PlayerOffer>(missing).is_err());
    }

    #[test]
    fn profile_offer_preserves_stage_identity_and_rejects_an_invalid_local_stage() {
        let unavailable = PlayerOffer {
            stage: "retired-arena".into(),
            ..Default::default()
        };
        assert!(unavailable.validate().is_err());
        let profile = PlayerSettings {
            stage: "arena-two".into(),
            ..Default::default()
        };
        let local = PlayerOffer::from_profile(&profile);
        assert_eq!(local.stage, "arena-two");
        let mut agreement = Agreement::new(local, 0);
        agreement.receive_offer(PlayerOffer::default()).unwrap();
        agreement.local.stage = "unknown-stage".into();
        assert!(agreement.accept_local().is_err());
        assert!(!agreement.local_ready);
        agreement.local.stage = "arena-two".into();
        agreement.accept_local().unwrap();
        assert_eq!(agreement.stage_id(), "arena-two");
    }
}
