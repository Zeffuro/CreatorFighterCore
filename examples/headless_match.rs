use creator_fighter::{
    replay::{replay, RecordedFrame, Snapshot},
    Input, Match, Phase, MAX_HP,
};

fn main() {
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    game.fighters[0].x = 500.0;
    game.fighters[1].x = 580.0;
    let initial = Snapshot::capture(&game);
    let mut frames = Vec::new();
    for i in 0..60 {
        let inputs = [
            Input {
                light: i == 0,
                ..Input::default()
            },
            Input::default(),
        ];
        frames.push(RecordedFrame {
            tick: game.tick,
            inputs,
        });
        game.step(inputs);
    }
    let replayed = replay(&initial, &frames).expect("contiguous input frames");
    assert!(game.fighters[1].hp < MAX_HP, "the punch must land");
    assert_eq!(Snapshot::capture(&game), Snapshot::capture(&replayed));
    println!(
        "Tick {}: P2 HP {}; replay matched",
        game.tick, game.fighters[1].hp
    );
}
