use super::*;

#[derive(Clone, Copy, Debug)]
enum Script {
    Idle,
    Jab,
    Confirm,
}

#[derive(Debug)]
struct Outcome {
    ticks: usize,
    hp: [i32; 2],
    hits: [usize; 2],
    blocks: usize,
}

fn fight(difficulty: Difficulty, script: Script) -> Outcome {
    let mut game = Match::new();
    game.phase = Phase::Fighting;
    game.fighters[0].x = 400.0;
    game.fighters[1].x = 470.0;
    let mut outcome = Outcome {
        ticks: 0,
        hp: [MAX_HP; 2],
        hits: [0; 2],
        blocks: 0,
    };
    for tick in 0..1800 {
        let player = &game.fighters[0];
        let distance = (game.fighters[1].x - player.x).abs();
        let mut input = Input::default();
        if !matches!(script, Script::Idle) {
            input.right = player.x < game.fighters[1].x;
            input.left = player.x > game.fighters[1].x;
        }
        match script {
            Script::Idle => {}
            Script::Jab => input.light = tick % Move::Light.total() as usize == 0,
            Script::Confirm => {
                if let Some(attack) = player.attack {
                    if player.hit_confirmed && attack.tick >= 7 {
                        match attack.kind {
                            Move::Light => input.kick = true,
                            Move::Kick => input.heavy = true,
                            Move::Heavy if player.energy >= 60.0 => input.special = true,
                            _ => {}
                        }
                    }
                } else if player.stun == 0 && distance < 130.0 {
                    input.light = true;
                }
            }
        }
        let hp = [game.fighters[0].hp, game.fighters[1].hp];
        game.step([input, game.cpu_input_with_difficulty(difficulty)]);
        for side in 0..2 {
            outcome.hits[side] += usize::from(game.fighters[1 - side].hp < hp[1 - side]);
        }
        outcome.blocks += game
            .events
            .iter()
            .filter(|event| matches!(event, Event::Hit { blocked: true, .. }))
            .count();
        outcome.ticks = tick + 1;
        outcome.hp = [game.fighters[0].hp, game.fighters[1].hp];
        if game.phase != Phase::Fighting {
            break;
        }
    }
    eprintln!("{difficulty:?}/{script:?}: {outcome:?}");
    outcome
}

#[test]
fn difficulty_changes_decisions_not_fighter_stats_or_player_timing() {
    assert_eq!(Difficulty::default(), Difficulty::Normal);
    for difficulty in Difficulty::ALL {
        let mut game = Match::new();
        game.phase = Phase::Fighting;
        assert!(game
            .fighters
            .iter()
            .all(|f| f.hp == MAX_HP && f.energy == 100.0));
        assert_eq!(
            game.cpu_input(),
            game.cpu_input_with_difficulty(Difficulty::Normal)
        );
        game.step([
            Input {
                jump: true,
                right: true,
                ..Input::default()
            },
            game.cpu_input_with_difficulty(difficulty),
        ]);
        assert!(game.fighters[0].y > 0.0);
        assert_eq!(game.fighters[0].vx, 4.8);
    }
}

#[test]
fn easy_is_beatable_with_a_deliberate_hit_confirm_script() {
    let easy = fight(Difficulty::Easy, Script::Confirm);
    let normal = fight(Difficulty::Normal, Script::Confirm);
    let hard = fight(Difficulty::Hard, Script::Confirm);
    assert_eq!(easy.hp[1], 0);
    assert!(easy.hp[0] > 0);
    assert!(easy.hits[0] >= 4);
    assert!(easy.hp[0] >= normal.hp[0] && normal.hp[0] >= hard.hp[0]);
}

#[test]
fn repetitive_jabs_meet_defense_and_difficulty_has_visible_openings() {
    let easy = fight(Difficulty::Easy, Script::Jab);
    let normal = fight(Difficulty::Normal, Script::Jab);
    let hard = fight(Difficulty::Hard, Script::Jab);
    assert!(easy.blocks > 0 && normal.blocks > 0 && hard.blocks > 0);
    assert!(easy.hp[0] < MAX_HP && normal.hp[0] < MAX_HP && hard.hp[0] < MAX_HP);
    assert!(easy.hits[0] > 0 && normal.hits[0] > 0);
    assert!(easy.hp[0] >= normal.hp[0] && normal.hp[0] >= hard.hp[0]);
}

#[test]
fn idle_opponent_is_still_attacked_on_easy() {
    let easy = fight(Difficulty::Easy, Script::Idle);
    assert!(easy.hits[1] > 0 && easy.hp[0] < MAX_HP);
}
