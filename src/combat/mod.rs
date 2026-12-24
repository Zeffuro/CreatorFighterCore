mod attacks;
mod character;
pub use character::CharacterId;
#[cfg(test)]
mod directional_tests;
pub use attacks::*;
mod actions;
mod collision;
#[cfg(test)]
mod conversion_tests;
mod conversions;
mod cpu;
mod difficulty;
mod fighter;
mod match_state;
#[cfg(test)]
mod motion_tests;
mod pose;
#[cfg(test)]
mod powerhouse_contact_tests;
mod powerhouse_pose;
mod powerhouse_state;
#[cfg(test)]
mod powerhouse_tests;
mod powerhouse_throw;
mod rules;
pub mod telemetry;
#[cfg(test)]
mod telemetry_tests;
mod throw_motion;
mod throws;
mod types;
pub use difficulty::Difficulty;
pub use fighter::Fighter;
pub use match_state::Match;
pub use pose::fighter_pose;
pub use powerhouse_throw::{HIGH_THROW_RELEASE_AGE, HIGH_THROW_TOSS_AGE};
pub use rules::MatchRules;
pub use throw_motion::THROW_TOSS_AGE;
pub use throws::{THROW_RANGE, THROW_RELEASE_AGE, THROW_TECH_CHECKS};
pub use types::*;

#[cfg(test)]
fn press_to_contact(game: &mut Match, kind: Move, mut inputs: [Input; 2]) {
    game.step(inputs);
    for input in &mut inputs {
        input.clear_edges();
    }
    let startup = game
        .fighters
        .iter()
        .filter_map(|f| f.attack)
        .find(|a| a.kind == kind)
        .map_or(kind.startup(), |a| a.spec().startup);
    for _ in 0..startup {
        game.step(inputs);
    }
}

#[cfg(test)]
mod collision_tests;
#[cfg(test)]
mod combo_tests;
#[cfg(test)]
mod contact_tests;
#[cfg(test)]
mod cpu_tests;
#[cfg(test)]
mod cpu_throw_tests;
#[cfg(test)]
mod difficulty_tests;
#[cfg(test)]
mod feel_tests;
#[cfg(test)]
mod guard_tests;
#[cfg(test)]
mod heavy_benchmark_tests;
#[cfg(test)]
mod impact_tests;
#[cfg(test)]
mod ko_tests;
#[cfg(test)]
mod phase_tests;
#[cfg(test)]
mod pressure_tests;
#[cfg(test)]
mod remaining_phase_tests;
#[cfg(test)]
mod result_tests;
#[cfg(test)]
mod round_pacing_tests;
#[cfg(test)]
mod rules_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod throw_arc_tests;
#[cfg(test)]
mod throw_tests;

#[cfg(test)]
mod special_impact_tests;

#[cfg(test)]
mod landing_tests;
