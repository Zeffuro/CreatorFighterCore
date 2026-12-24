use creator_fighter::{Event, Match, Move};

#[derive(Clone, Debug, Default)]
pub struct Basics {
    pub step: usize,
    pub landed: bool,
    tick: Option<u64>,
}

impl Basics {
    pub fn reset_attempt(&mut self) {
        self.landed = false;
        self.tick = None;
    }

    pub fn observe(&mut self, game: &Match) -> bool {
        if self.tick == Some(game.tick) {
            return false;
        }
        self.tick = Some(game.tick);
        let expected = [Move::Light, Move::Kick, Move::Heavy][self.step.min(2)];
        self.landed |= game.events.iter().any(|event| {
            matches!(event,
            Event::Hit { attacker: 0, kind, blocked: false, .. } if *kind == expected)
        });
        if self.landed
            && game.hitstop == 0
            && game
                .fighters
                .iter()
                .all(|fighter| fighter.attack.is_none() && fighter.stun == 0)
        {
            self.step += 1;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use creator_fighter::{CharacterId, Input, MatchRules, Phase};

    #[test]
    fn real_separate_hits_teach_buttons_without_requiring_a_combo() {
        for character in [CharacterId::Striker, CharacterId::Powerhouse] {
            let mut basics = Basics::default();
            for input in [
                Input {
                    light: true,
                    ..Input::default()
                },
                Input {
                    kick: true,
                    ..Input::default()
                },
                Input {
                    heavy: true,
                    ..Input::default()
                },
            ] {
                basics.reset_attempt();
                let mut game = Match::with_fighters(MatchRules::default(), [character; 2]);
                game.phase = Phase::Fighting;
                game.fighters[0].x = 430.0;
                game.fighters[1].x = 478.0;
                game.step([input, Input::default()]);
                let mut advanced = basics.observe(&game);
                for _ in 0..120 {
                    if advanced {
                        break;
                    }
                    game.step([Input::default(); 2]);
                    advanced = basics.observe(&game);
                }
                assert!(advanced, "{character:?} step {}", basics.step);
                assert!(basics.landed);
            }
            assert_eq!(basics.step, 3);
        }
    }

    #[test]
    fn wrong_button_does_not_advance_the_button_lesson() {
        let mut basics = Basics::default();
        let mut game = Match::with_fighters(MatchRules::default(), [CharacterId::Striker; 2]);
        game.phase = Phase::Fighting;
        game.fighters[0].x = 430.0;
        game.fighters[1].x = 478.0;
        for i in 0..90 {
            game.step([
                Input {
                    heavy: i == 0,
                    ..Input::default()
                },
                Input::default(),
            ]);
            assert!(!basics.observe(&game));
        }
        assert_eq!(basics.step, 0);
        assert!(!basics.landed);
    }
}
