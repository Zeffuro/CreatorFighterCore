The lobby exchanges WebRTC signaling at `/lobby`; gameplay uses peer data
channels directly. `/health` returns `ok`.

Build with `cargo build --manifest-path lobby/Cargo.toml --release -p
creator-fighter-lobby`. Run with `CF_LOBBY_PUBLIC=true`,
`CF_LOBBY_BIND=0.0.0.0:8080`, and `CF_LOBBY_ORIGINS=https://your-game.example`.
Origins must exactly match the browser origin. Terminate HTTPS/WSS at the proxy.
Use `creator-fighter-lobby --healthcheck` for the container health check.

Optional bounds: `CF_LOBBY_MAX_ROOMS` (default 4),
`CF_LOBBY_MAX_CONNECTIONS` (16), `CF_LOBBY_ROOM_TTL` (600 seconds, range 10–600).
An authenticated host may send `extend` once before a guest joins. This adds
one configured interval to the original deadline without changing the room
token, with an `extended` response containing `remaining_secs`. Total room
lifetime is bounded to twice the configured interval. Guests, repeated requests
and requests after a guest joins do not extend the deadline.
`CF_LOBBY_STUN_URLS` defaults to `stun:stun.cloudflare.com:3478`.
TURN is disabled by default and cannot issue credentials in public mode.
Networks that block direct peer connectivity will time out.

The native application uses `creator-fighter-connect` with its `native` feature.
Its two negotiated binary channels are `creator-fighter-control` (ID 0, reliable
and ordered) and `creator-fighter-input` (ID 1, unordered, zero retransmissions),
both using protocol `creator-fighter-netplay-v1`. Peer packets are limited to
1024 bytes; signaling messages to 40 KiB. The signaling protocol requires exact
session identities: core `creator-fighter`, a 64-character lowercase hexadecimal
source build hash, a matching rules compatibility hash, and `shared_console`.

The Rust sources derive from zeff-boy under MIT OR Apache-2.0; see `NOTICE` and
the included license texts.
