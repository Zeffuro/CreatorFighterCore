# CreatorFighterCore

The headless fighting simulation extracted from CreatorFighter v0.7.9 (source commit `44b1080eeef64a35060c44c1c08fc2daf5623406`). This is an independent private repository with fresh history.

## Included

- 60 Hz simulation, movement, attacks, directional inputs, input buffering, combos, hitstop, meter, guarding, throws, projectiles, round rules and CPU opponents.
- Per-pose hit/hurt boxes and throw attachment coordinates, retained as numeric simulation data. The two existing fighter definitions and their balance are intentionally unchanged.
- Match snapshots, deterministic replay, transport-independent rollback, confirmed events and round telemetry.
- Original core regression tests and headless balance examples.

No sprites, textures, animation atlases, fonts, sound, music, stage art, game menus, rendering framework, web client or lobby server. It is a Rust library, not a standalone graphical game. Character definitions are still the original two built-in archetypes; adding arbitrary roster definitions is a separate change.

## Use

```rust
use creator_fighter::{Input, Match};

let mut game = Match::new();
game.step([Input::default(), Input::default()]);
// Render the state and consume game.events in your own front end.
```

Advance one `Match::step` per simulation tick (60 Hz). Supply held movement/guard inputs and fresh action edges. For network play, use `netcode::Rollback` with your own transport and consume its confirmed events, not speculative presentation effects. The extracted build metadata differs from the original full game; wire compatibility with it is not asserted.

```sh
cargo test --locked --all-targets
cargo run --locked --example headless_match
cargo check --locked --target wasm32-unknown-unknown --lib
```
