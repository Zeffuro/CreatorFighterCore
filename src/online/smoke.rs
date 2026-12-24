use super::Online;
use creator_fighter::{Event, Input};

pub struct Smoke {
    pub room: String,
    #[cfg(not(target_arch = "wasm32"))]
    output: String,
    frames: u64,
    last_tick: Option<u64>,
    last_room: String,
    pub hashes: Vec<(u64, String)>,
    pub throw_fixture: bool,
    throw_counts: [u32; 3],
    throw_events: Vec<serde_json::Value>,
}

impl Smoke {
    pub fn from_args() -> Option<Self> {
        #[cfg(target_arch = "wasm32")]
        {
            None
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let args: Vec<_> = std::env::args().collect();
            if !args.iter().any(|a| a == "--netplay-smoke") {
                return None;
            }
            let value = |key| {
                args.iter()
                    .position(|a| a == key)
                    .and_then(|i| args.get(i + 1))
                    .cloned()
            };
            Some(Self {
                room: value("--room").unwrap_or_default(),
                output: value("--net-output")
                    .unwrap_or_else(|| "artifacts/netplay-native.json".into()),
                frames: value("--net-frames")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(900),
                last_tick: None,
                last_room: String::new(),
                hashes: Vec::new(),
                throw_fixture: args.iter().any(|a| a == "--throw-fixture"),
                throw_counts: [0; 3],
                throw_events: Vec::new(),
            })
        }
    }

    pub fn input(online: &Online) -> Input {
        let Some(game) = online.game() else {
            return Input::default();
        };
        let tick = game.tick;
        let distance = (game.fighters[0].x - game.fighters[1].x).abs();
        Input {
            left: game.fighters[online.local_player].x > game.fighters[1 - online.local_player].x
                && distance > 66.0,
            right: game.fighters[online.local_player].x < game.fighters[1 - online.local_player].x
                && distance > 66.0,
            light: tick % 120 == 20,
            kick: tick % 120 == 26,
            heavy: tick % 120 == 34,
            special: tick % 240 == 100,
            jump: tick % 240 == 150,
            guard: online.local_player == 1 && tick % 120 < 15,
            ..Input::default()
        }
    }

    #[allow(dead_code)]
    pub fn throw_input(online: &Online) -> Input {
        let Some(game) = online.game() else {
            return Input::default();
        };
        if game.tick >= 240 {
            return Self::input(online);
        }
        let role = online.local_player;
        let distance = (game.fighters[0].x - game.fighters[1].x).abs();
        Input {
            left: role == 1 && distance > 54.0 && game.tick < 132,
            right: role == 0 && distance > 54.0 && game.tick < 182,
            throw: if role == 0 {
                matches!(game.tick, 142 | 182)
            } else {
                game.tick == 151
            },
            guard: role == 1 && (132..202).contains(&game.tick),
            ..Input::default()
        }
    }

    #[allow(dead_code)]
    pub fn observe(&mut self, events: &[Event], tick: u64) {
        for event in events {
            let (index, phase, attacker) = match event {
                Event::ThrowCapture { attacker, .. } => (0, "capture", Some(*attacker)),
                Event::ThrowTech { .. } => (1, "tech", None),
                Event::ThrowRelease { attacker, .. } => (2, "release", Some(*attacker)),
                _ => continue,
            };
            self.throw_counts[index] += 1;
            self.throw_events
                .push(serde_json::json!({"phase": phase, "attacker": attacker,
                "observedTick": tick}));
        }
    }

    pub fn record(&mut self, online: &Online) -> bool {
        let tick = online.game().map_or(0, |game| game.tick);
        let done = tick >= self.frames || online.error.is_some();
        if let Some((tick, hash)) = online
            .rollback
            .as_ref()
            .and_then(|r| r.confirmed_checksum())
        {
            if self.hashes.last().is_none_or(|(last, _)| tick >= last + 60) {
                self.hashes.push((tick, format!("{hash:016x}")));
            }
        }
        if self.last_tick.is_none_or(|previous| tick >= previous + 30)
            || self.last_room != online.room
            || done
        {
            let mut value = online.telemetry();
            value["done"] = done.into();
            value["hashes"] = serde_json::to_value(&self.hashes).unwrap();
            value["throwFixture"] = self.throw_fixture.into();
            value["throwCounts"] = serde_json::json!({"capture": self.throw_counts[0],
                "tech": self.throw_counts[1], "release": self.throw_counts[2]});
            value["throwEvents"] = serde_json::to_value(&self.throw_events).unwrap();
            if let Some(game) = online.game() {
                value["hp"] = serde_json::json!(game.fighters.each_ref().map(|fighter| fighter.hp));
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                if let Some(parent) = std::path::Path::new(&self.output).parent() {
                    std::fs::create_dir_all(parent).ok();
                }
                let temporary = format!("{}.tmp", self.output);
                std::fs::write(&temporary, value.to_string()).expect("write netplay smoke result");
                std::fs::rename(&temporary, &self.output).expect("replace netplay smoke result");
            }
            self.last_tick = Some(tick);
            self.last_room.clone_from(&online.room);
        }
        done
    }
}
