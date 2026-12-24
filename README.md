# CreatorFighterCore

Renderer-independent 2D fighter systems extracted from CreatorFighter v0.7.9 (source commit `44b1080eeef64a35060c44c1c08fc2daf5623406`). The source game's two combat styles are retained as neutral **Striker** and **Powerhouse** archetypes, with their original moves, balance and numeric collision geometry.

## Modules

- `combat`, `replay`, `netcode`: 60 Hz simulation, movement, inputs, hit/hurt boxes, throws, projectiles, combos, stun, guard, CPU, rules, telemetry, snapshots, replay and transport-independent rollback.
- `training`: programmable dummy, practice routes, coaching, rehearsal and navigation state.
- `presentation`, `dialogue`, `localization`, `stages`: renderer-independent feedback, timing, dialogue/catalog parsers, and neutral stage and language fixtures. No original arena or dialogue content is needed.
- `profile`, `input`, `touch`: normalized settings, safe native persistence, input combining and browser touch adapter.
- `gamepad` (`controllers` feature): mappings, hotplug, input edges, rumble and native/browser adapters.
- `online` (`online` feature): actual online session handshake, ready/rematch logic, invite code parsing, peer transport adapters, confirmed events and rollback integration.
- `lobby/`: separate Cargo workspace containing the signaling-only Axum server, protocol and direct native WebRTC transport, with their original MIT/Apache license and notice. No gameplay relay by default.
- `web/`: optional browser adapters for netplay, gamepads, touch and fullscreen. Use their documented Miniquad import bridge or adapt them to your host; no game shell or bundled visual/audio content.

No sprites, portraits, textures, animation atlases, fonts, sound, music, stage art, or original render/UI framework. JSON collision data is simulation input rather than artwork. Stage and dialogue fixtures are neutral examples; replace them for your own game. These are still two built-in archetypes, not a fully data-driven roster authoring framework.

## Use the library

```rust
use creator_fighter::{Input, Match};

let mut game = Match::new();
game.step([Input::default(), Input::default()]);
// Render the state and consume game.events in your own front end.
```

Advance one `Match::step` per simulation tick (60 Hz). Supply held movement/guard inputs and fresh action edges. For network play, use `netcode::Rollback` with your own transport or enable `online` and use `online::Online`. Consume confirmed events, not speculative presentation effects. The extracted build metadata differs from the original full game; wire compatibility with it is not asserted.

## Local lobby

The default native client targets `ws://127.0.0.1:8080/lobby`. Override with `CREATOR_FIGHTER_LOBBY_URL` for your own server. In PowerShell, start a loopback-only test server in a separate terminal:

```powershell
$env:CF_LOBBY_PUBLIC = 'true'
$env:CF_LOBBY_BIND = '127.0.0.1:8080'
$env:CF_LOBBY_STUN_URLS = ''
cargo run --manifest-path lobby/Cargo.toml -p creator-fighter-lobby
```

Then use `cargo run --features online --example netplay_headless -- --netplay-smoke --net-output artifacts/host.json`; a second process joins with `--room <room-code> --net-output artifacts/guest.json`. Use matching builds. See `lobby/README.md` for deployment configuration. Public deployment is optional and is not included here.

## Verification

```sh
cargo test --locked --all-targets
cargo test --locked --all-targets --all-features
cargo run --locked --example headless_match
cargo check --locked --target wasm32-unknown-unknown --lib --all-features
cargo test --locked --manifest-path lobby/Cargo.toml --workspace --features creator-fighter-connect/native
node --test tools/*.test.mjs
```
