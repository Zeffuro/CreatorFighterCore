use super::*;
use crate::{Match, Phase};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActiveBubble {
    pub speaker: usize,
    pub event: DialogueEvent,
    pub line_index: usize,
}

pub struct Director {
    fighters: [String; 2],
    prefight_order: [usize; 2],
    prefight: u16,
    remaining: u16,
    active: Option<ActiveBubble>,
    selection: usize,
    round: u16,
    last_tick: u64,
    victory_round: Option<u16>,
    taunt_counts: [usize; 2],
}

impl Default for Director {
    fn default() -> Self {
        Self::new()
    }
}

impl Director {
    pub fn new() -> Self {
        Self::with_fighters(FIGHTER_IDS)
    }

    pub fn with_fighters(fighters: [&str; 2]) -> Self {
        Self {
            fighters: fighters.map(str::to_owned),
            prefight_order: [0, 1],
            prefight: PREFIGHT_LINE_TICKS * 2,
            remaining: PREFIGHT_LINE_TICKS,
            active: Some(ActiveBubble {
                speaker: 0,
                event: DialogueEvent::Prefight,
                line_index: 0,
            }),
            selection: 0,
            round: 1,
            last_tick: 0,
            victory_round: None,
            taunt_counts: [0; 2],
        }
    }

    pub fn with_catalog(fighters: [&str; 2], catalog: &DialogueCatalog) -> Self {
        let mut director = Self::with_fighters(fighters);
        director.prefight_order = catalog.prefight_order(fighters);
        director.active.as_mut().unwrap().speaker = director.prefight_order[0];
        director
    }

    pub fn reset(&mut self) {
        let selection = self.selection.wrapping_add(1);
        let fighters = self.fighters.clone();
        let order = self.prefight_order;
        *self = Self::with_fighters([&fighters[0], &fighters[1]]);
        self.prefight_order = order;
        self.active.as_mut().unwrap().speaker = order[0];
        self.selection = selection;
        self.active.as_mut().unwrap().line_index = selection;
    }

    pub fn blocks_combat(&self) -> bool {
        self.prefight > 0
    }
    pub fn finish_intro(&mut self) {
        self.prefight = 0;
        self.remaining = 0;
        self.active = None;
    }
    pub fn active(&self) -> Option<ActiveBubble> {
        self.active
    }

    pub fn confirm_taunt(&mut self, player: usize) {
        if player >= 2
            || self.prefight > 0
            || self
                .active
                .is_some_and(|bubble| bubble.event == DialogueEvent::Victory)
        {
            return;
        }
        let index = self.selection.wrapping_add(self.taunt_counts[player]);
        self.taunt_counts[player] = self.taunt_counts[player].wrapping_add(1);
        self.remaining = TAUNT_LINE_TICKS;
        self.active = Some(ActiveBubble {
            speaker: player,
            event: DialogueEvent::Taunt,
            line_index: index,
        });
    }
    pub fn remaining_ticks(&self) -> u16 {
        self.remaining
    }

    pub fn line<'a>(&self, catalog: &'a DialogueCatalog, english: bool) -> Option<&'a str> {
        self.active.map(|active| {
            catalog.line(
                &self.fighters[active.speaker],
                &self.fighters[1 - active.speaker],
                active.event,
                active.line_index,
                english,
            )
        })
    }

    pub fn step(&mut self, game: &Match) {
        if game.tick < self.last_tick || game.round < self.round {
            self.reset();
        }
        let elapsed = game
            .tick
            .saturating_sub(self.last_tick)
            .min(u64::from(u16::MAX)) as u16;
        self.last_tick = game.tick;
        if game.round != self.round {
            self.round = game.round;
            self.prefight = 0;
            self.remaining = 0;
            self.active = None;
            self.victory_round = None;
        }
        if self.prefight > 0 {
            if matches!(game.phase, Phase::Intro(_)) {
                self.prefight -= 1;
                if self.prefight == 0 {
                    self.active = None;
                    self.remaining = 0;
                } else {
                    self.remaining = (self.prefight - 1) % PREFIGHT_LINE_TICKS + 1;
                    self.active = Some(ActiveBubble {
                        speaker: self.prefight_order
                            [usize::from(self.prefight <= PREFIGHT_LINE_TICKS)],
                        event: DialogueEvent::Prefight,
                        line_index: self.selection,
                    });
                }
                return;
            }
            self.prefight = 0;
        }
        let winner = match game.phase {
            Phase::RoundEnd { winner, .. } => winner,
            Phase::MatchEnd { winner } => Some(winner),
            _ => {
                if let Some(bubble) = self
                    .active
                    .filter(|bubble| bubble.event == DialogueEvent::Taunt)
                {
                    let actor = &game.fighters[bubble.speaker];
                    if actor.hp > 0
                        && actor.stun == 0
                        && actor.attack.is_none()
                        && !actor.walking
                        && actor.y == 0.0
                    {
                        if elapsed > 0 {
                            self.remaining = self.remaining.saturating_sub(elapsed);
                        }
                        if self.remaining > 0 {
                            return;
                        }
                    }
                }
                self.active = None;
                self.remaining = 0;
                return;
            }
        };
        let Some(winner) = winner.filter(|&winner| winner < 2) else {
            self.active = None;
            self.remaining = 0;
            return;
        };
        if game.hitstop > 0 || game.ko_slowdown > 0 {
            self.active = None;
            self.remaining = 0;
            return;
        }
        if self.victory_round != Some(game.round) {
            self.victory_round = Some(game.round);
            self.remaining = VICTORY_TICKS;
            self.active = Some(ActiveBubble {
                speaker: winner,
                event: DialogueEvent::Victory,
                line_index: self
                    .selection
                    .wrapping_add(usize::from(game.round.saturating_sub(1))),
            });
        } else if elapsed > 0 {
            self.remaining = self.remaining.saturating_sub(elapsed);
            if self.remaining == 0 {
                self.active = None;
            }
        }
    }
}
