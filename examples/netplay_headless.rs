#[cfg(target_arch = "wasm32")]
fn main() {
    println!("SKIP: headless native netplay requires a native target");
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    use creator_fighter::{
        online::{smoke::Smoke, Online},
        profile,
    };
    use std::time::{Duration, Instant};

    let Some(mut smoke) = Smoke::from_args() else {
        eprintln!("Use --netplay-smoke [--room CODE] [--net-output PATH] [--net-frames N] [--throw-fixture]");
        return std::process::ExitCode::from(2);
    };
    let epoch = Instant::now();
    let frame = Duration::from_secs_f64(1.0 / 60.0);
    let mut next_tick = epoch;
    let mut started_at = None;
    let mut online = Online::default();
    online.open(&smoke.room, 0.0, &profile::PlayerSettings::default());
    loop {
        let now = Instant::now();
        online.poll(now.duration_since(epoch).as_secs_f64());
        if online.can_ready() {
            online.ready();
        }
        if online.take_started() {
            started_at = Some(now);
            next_tick = now;
        }
        if online.active() {
            for _ in 0..6 {
                if now < next_tick {
                    break;
                }
                let input = if smoke.throw_fixture {
                    Smoke::throw_input(&online)
                } else {
                    Smoke::input(&online)
                };
                match online.step(input) {
                    Ok(result) => smoke.observe(&result.events, online.game().unwrap().tick),
                    Err(error) => {
                        online.disconnect(error);
                        break;
                    }
                }
                next_tick += frame;
                if smoke.record(&online) {
                    break;
                }
            }
            if next_tick <= now {
                next_tick = now + frame;
            }
        } else {
            next_tick = now;
        }
        if started_at.is_none() && now.duration_since(epoch) >= Duration::from_secs(60) {
            online.disconnect("Headless peer timed out waiting for Ready".into());
        } else if started_at
            .is_some_and(|start| now.duration_since(start) >= Duration::from_secs(60))
        {
            online.disconnect("Headless peer exceeded the bounded gameplay duration".into());
        }
        if smoke.record(&online) {
            // Match the game smoke runner: failures are reported in the JSON receipt.
            online.leave();
            return std::process::ExitCode::SUCCESS;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}
