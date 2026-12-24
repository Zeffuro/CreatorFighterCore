use crate::{Input, Match};

pub const INPUT_FORMAT_VERSION: u16 = 3;
const KNOWN_INPUT_BITS: u16 = (1 << 12) - 1;

pub fn pack_input(input: Input) -> u16 {
    let input = input.normalized();
    [
        input.left,
        input.right,
        input.down,
        input.jump,
        input.light,
        input.heavy,
        input.special,
        input.kick,
        input.special2,
        input.taunt,
        input.guard,
        input.throw,
    ]
    .into_iter()
    .enumerate()
    .fold(0, |bits, (index, value)| bits | (u16::from(value) << index))
}

pub fn unpack_input(bits: u16) -> Result<Input, &'static str> {
    if bits & !KNOWN_INPUT_BITS != 0 {
        return Err("unknown input bits");
    }
    let pressed = |index: u32| bits & (1u16 << index) != 0;
    Ok(Input {
        left: pressed(0),
        right: pressed(1),
        down: pressed(2),
        jump: pressed(3),
        light: pressed(4),
        heavy: pressed(5),
        special: pressed(6),
        kick: pressed(7),
        special2: pressed(8),
        taunt: pressed(9),
        guard: pressed(10),
        throw: pressed(11),
    }
    .normalized())
}

pub fn predicted_input(mut previous: Input) -> Input {
    previous.clear_edges();
    previous.normalized()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    state: Match,
}

impl Snapshot {
    pub fn capture(game: &Match) -> Self {
        let mut state = game.clone();
        state.events.clear();
        Self { state }
    }

    pub fn tick(&self) -> u64 {
        self.state.tick
    }

    pub fn health(&self) -> (u16, [i32; 2]) {
        (
            self.state.round,
            self.state.fighters.each_ref().map(|fighter| fighter.hp),
        )
    }

    pub fn state(&self) -> &Match {
        &self.state
    }

    pub fn restore(&self) -> Match {
        self.state.clone()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RecordedFrame {
    pub tick: u64,
    pub inputs: [Input; 2],
}

pub fn replay(snapshot: &Snapshot, frames: &[RecordedFrame]) -> Result<Match, &'static str> {
    let mut game = snapshot.restore();
    for frame in frames {
        if frame.tick != game.tick {
            return Err("nonconsecutive replay frame");
        }
        game.step(frame.inputs);
        // Resimulation must not replay sound, sparks or other presentation effects.
        game.events.clear();
    }
    Ok(game)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Phase;

    fn ready() -> Match {
        let mut game = Match::new();
        game.phase = Phase::Fighting;
        game.fighters[0].x = 280.0;
        game.fighters[1].x = 350.0;
        game
    }

    #[test]
    fn input_format_round_trips_and_prediction_never_repeats_edges() {
        for bits in 0..=KNOWN_INPUT_BITS {
            let input = unpack_input(bits).unwrap();
            let canonical = if bits & 3 == 3 { bits & !3 } else { bits };
            assert_eq!(pack_input(input), canonical);
            let predicted = predicted_input(input);
            assert_eq!(pack_input(predicted), canonical & (7 | (1 << 10)));
        }
        assert!(unpack_input(1 << 12).is_err());
        assert!(unpack_input(u16::MAX).is_err());
    }

    #[test]
    fn snapshot_restores_hitstop_and_buffered_actions_exactly() {
        let mut game = ready();
        game.step([
            Input {
                kick: true,
                ..Input::default()
            },
            Input::default(),
        ]);
        for _ in 0..crate::Move::Kick.startup() {
            game.step([Input::default(); 2]);
        }
        game.step([
            Input {
                kick: true,
                ..Input::default()
            },
            Input::default(),
        ]);
        assert!(game.hitstop > 0);
        let checkpoint = Snapshot::capture(&game);
        let mut restored = checkpoint.restore();
        for _ in 0..120 {
            game.step([Input::default(); 2]);
            restored.step([Input::default(); 2]);
            assert_eq!(Snapshot::capture(&game), Snapshot::capture(&restored));
        }
        assert!(checkpoint.restore().events.is_empty());
    }

    #[test]
    fn late_guard_input_corrects_a_predicted_hit_without_duplicate_effects() {
        let frames: Vec<_> = (0..180)
            .map(|tick| RecordedFrame {
                tick,
                inputs: [
                    Input {
                        kick: tick == 20,
                        ..Input::default()
                    },
                    Input {
                        right: tick == 27,
                        ..Input::default()
                    },
                ],
            })
            .collect();
        let start = Snapshot::capture(&ready());
        let before_contact = Snapshot::capture(&replay(&start, &frames[..20]).unwrap());
        let mut wrong_frames = frames[20..28].to_vec();
        wrong_frames[7].inputs[1] = Input::default();
        let wrong = replay(&before_contact, &wrong_frames).unwrap();
        let corrected = replay(&before_contact, &frames[20..28]).unwrap();
        assert_ne!(Snapshot::capture(&wrong), Snapshot::capture(&corrected));
        assert!(wrong.fighters[1].hp < corrected.fighters[1].hp);
        let final_corrected = replay(&Snapshot::capture(&corrected), &frames[28..]).unwrap();
        let final_reference = replay(&start, &frames).unwrap();
        assert_eq!(
            Snapshot::capture(&final_corrected),
            Snapshot::capture(&final_reference)
        );
        assert!(final_corrected.events.is_empty());
        assert!(replay(&before_contact, &frames[21..27]).is_err());
    }
}
