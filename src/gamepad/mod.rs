mod config;
mod family;
mod platform;
pub use config::{ControlAction, ControlPreset, ControlsSettings, PadButton};
use creator_fighter::Input;
pub use family::PromptFamily;
use platform::PlatformPads;

const LEFT: u32 = 1;
const RIGHT: u32 = 2;
const DOWN: u32 = 4;
const SOUTH: u32 = 8;
const LIGHT: u32 = 16;
const HEAVY: u32 = 32;
const SOLAR: u32 = 64;
const START: u32 = 128;
const BACK: u32 = 256;
const UP: u32 = 512;
const KICK: u32 = 1024;
const SOLAR_CLUB: u32 = 2048;
const TAUNT: u32 = 4096;
const GUARD: u32 = 8192;
const THROW: u32 = 16384;
const TRAINING_RETRY: u32 = 32768;
const TRAINING_NEXT: u32 = 65536;

#[derive(Default)]
pub struct PadFrame {
    pub inputs: [Input; 2],
    pub confirm: bool,
    pub pause: bool,
    pub back: bool,
    pub menu_back: bool,
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub activity: bool,
    pub disconnected: bool,
    pub connected: u8,
    pub unmapped: u8,
    pub training_retry: bool,
    pub training_next: bool,
    pub family: PromptFamily,
    pub captured: Option<PadButton>,
}

pub struct Gamepads {
    platform: PlatformPads,
    previous: [u32; 2],
    connected: [bool; 2],
    navigation: [Navigation; 2],
    generations: [u32; 2],
    seen: [bool; 2],
    settings: ControlsSettings,
    capture: Option<bool>,
    suppress_edges: bool,
}

impl Gamepads {
    pub fn new() -> Self {
        Self {
            platform: PlatformPads::new(),
            previous: [0; 2],
            connected: [false; 2],
            navigation: [Navigation::default(); 2],
            generations: [0; 2],
            seen: [false; 2],
            settings: ControlsSettings::load(),
            capture: None,
            suppress_edges: false,
        }
    }
    pub fn configure(&mut self, settings: ControlsSettings) {
        self.settings = settings.normalized();
        self.suppress_edges = true;
        if self.settings.rumble == 0 {
            self.stop_rumble();
        }
    }
    pub fn begin_capture(&mut self) {
        self.capture = Some(false);
        self.stop_rumble();
    }
    pub fn cancel_capture(&mut self) {
        self.capture = None;
        self.suppress_edges = true;
    }
    pub fn rumble_supported(&self, player: usize) -> bool {
        player < 2 && self.platform.rumble_supported(player)
    }
    pub fn rumble(&mut self, player: usize, weak: f32, strong: f32, duration_ms: u32) {
        if player >= 2 || self.settings.rumble == 0 {
            return;
        }
        let gain = f32::from(self.settings.rumble) / 100.0;
        let bounded = |value: f32| {
            if value.is_finite() {
                value.clamp(0.0, 1.0) * gain
            } else {
                0.0
            }
        };
        self.platform
            .rumble(player, bounded(weak), bounded(strong), duration_ms.min(500));
    }
    pub fn stop_rumble(&mut self) {
        self.platform.stop_rumble();
    }
    pub fn poll(&mut self, now: f64) -> PadFrame {
        let pads = self.platform.poll();
        let mut frame = self.process(pads, self.platform.unmapped(), now);
        let active = pads
            .iter()
            .position(|(mask, connected, _)| *connected && *mask != 0)
            .or_else(|| pads.iter().position(|(_, connected, _)| *connected))
            .unwrap_or(0);
        frame.family = self.platform.family(active);
        frame
    }
    fn process(&mut self, pads: [(u32, bool, u32); 2], unmapped: u8, now: f64) -> PadFrame {
        let mut frame = PadFrame {
            unmapped,
            ..PadFrame::default()
        };
        let eligible = PadButton::ALL
            .iter()
            .fold(0, |mask, button| mask | button.mask());
        let capturing = self.capture.is_some();
        if self.capture == Some(false)
            && pads
                .iter()
                .all(|(mask, connected, _)| !connected || mask & eligible == 0)
        {
            self.capture = Some(true);
        }
        for (i, &(raw_mask, connected, generation)) in pads.iter().enumerate() {
            let mask = neutral_directions(raw_mask);
            let replacement = connected
                && (self.generations[i] != generation || (!self.connected[i] && self.seen[i]));
            self.generations[i] = generation;
            if replacement {
                self.navigation[i] = Navigation {
                    held: mask & (LEFT | RIGHT | UP | DOWN),
                    repeat_at: now + 0.28,
                };
            }
            let edge = if replacement || self.suppress_edges {
                0
            } else {
                mask & !self.previous[i]
            };
            let navigation = if replacement {
                0
            } else {
                self.navigation[i].step(mask, now)
            };
            if capturing && self.capture == Some(true) && connected && !replacement {
                frame.captured = frame.captured.or_else(|| {
                    PadButton::ALL
                        .into_iter()
                        .find(|button| edge & button.mask() != 0)
                });
            }
            let mapped = self.settings.map(mask);
            let mapped_edge = self.settings.map(edge);
            frame.inputs[i] = decode(mapped, mapped_edge);
            frame.confirm |= edge & (SOUTH | START) != 0;
            frame.pause |= edge & START != 0;
            frame.back |= edge & BACK != 0;
            frame.menu_back |= edge & (BACK | SOLAR) != 0;
            frame.training_retry |= edge & TRAINING_RETRY != 0;
            frame.training_next |= edge & TRAINING_NEXT != 0;
            frame.up |= navigation & UP != 0;
            frame.down |= navigation & DOWN != 0;
            frame.left |= navigation & LEFT != 0;
            frame.right |= navigation & RIGHT != 0;
            frame.activity |= connected && (edge != 0 || navigation != 0);
            frame.disconnected |= self.connected[i] && (!connected || replacement);
            frame.connected += u8::from(connected);
            self.previous[i] = mask;
            self.connected[i] = connected;
            self.seen[i] |= connected;
        }
        self.suppress_edges = false;
        if capturing {
            frame = PadFrame {
                captured: frame.captured,
                connected: frame.connected,
                disconnected: frame.disconnected,
                unmapped: frame.unmapped,
                family: frame.family,
                activity: frame.captured.is_some() || frame.back,
                back: frame.back,
                menu_back: frame.back,
                ..PadFrame::default()
            };
            if frame.captured.is_some() {
                self.capture = None;
                self.suppress_edges = true;
            }
        }
        if frame.disconnected {
            self.stop_rumble();
        }
        frame
    }
}

fn decode(held: u32, edge: u32) -> Input {
    Input {
        left: held & LEFT != 0,
        right: held & RIGHT != 0,
        down: held & DOWN != 0,
        jump: edge & UP != 0,
        light: edge & LIGHT != 0,
        heavy: edge & HEAVY != 0,
        special: edge & SOLAR != 0,
        kick: edge & KICK != 0,
        special2: edge & SOLAR_CLUB != 0,
        taunt: edge & TAUNT != 0,
        guard: held & GUARD != 0,
        throw: edge & THROW != 0,
    }
}

fn neutral_directions(mut mask: u32) -> u32 {
    if mask & (LEFT | RIGHT) == (LEFT | RIGHT) {
        mask &= !(LEFT | RIGHT);
    }
    if mask & (UP | DOWN) == (UP | DOWN) {
        mask &= !(UP | DOWN);
    }
    mask
}

#[cfg(any(not(target_arch = "wasm32"), test))]
pub(super) fn axis_direction(value: f32, previous: i8) -> i8 {
    let direction = if value > 0.0 { 1 } else { -1 };
    let threshold = if direction == previous { 0.25 } else { 0.35 };
    if value.is_finite() && value.abs() >= threshold {
        direction
    } else {
        0
    }
}

#[derive(Default, Clone, Copy)]
struct Navigation {
    held: u32,
    repeat_at: f64,
}
impl Navigation {
    fn step(&mut self, mask: u32, now: f64) -> u32 {
        let held = mask & (LEFT | RIGHT | UP | DOWN);
        if held != self.held {
            self.held = held;
            self.repeat_at = now + 0.28;
            held
        } else if held != 0 && now >= self.repeat_at {
            self.repeat_at = now + 0.09;
            held
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn held_buttons_do_not_repeat_attacks() {
        let first = decode(LEFT | LIGHT, LIGHT);
        let held = decode(LEFT | LIGHT, 0);
        assert!(first.light && first.left);
        assert!(held.left && !held.light);
    }
    #[test]
    fn throw_trigger_is_an_edge_and_guard_can_be_held_during_tech() {
        let first = decode(THROW | GUARD, THROW);
        assert!(first.throw && first.guard);
        let held = decode(THROW | GUARD, 0);
        assert!(!held.throw && held.guard);
        assert!(decode(TAUNT, TAUNT).taunt);
    }
    #[test]
    fn face_button_kick_does_not_jump_and_opposites_are_neutral() {
        let input = decode(SOUTH | KICK, SOUTH | KICK);
        assert!(input.kick && !input.jump);
        assert_eq!(neutral_directions(UP | DOWN | LEFT | RIGHT | LIGHT), LIGHT);
    }
    #[test]
    fn stick_hysteresis_ignores_drift_without_chattering() {
        assert_eq!(axis_direction(0.2, 0), 0);
        assert_eq!(axis_direction(0.36, 0), 1);
        assert_eq!(axis_direction(0.3, 1), 1);
        assert_eq!(axis_direction(0.24, 1), 0);
        assert_eq!(axis_direction(-0.36, 1), -1);
        assert_eq!(axis_direction(f32::NAN, 0), 0);
    }
    #[test]
    fn menu_repeat_uses_elapsed_time_and_resets_on_release() {
        let mut navigation = Navigation::default();
        assert_eq!(navigation.step(DOWN, 0.0), DOWN);
        assert_eq!(navigation.step(DOWN, 0.27), 0);
        assert_eq!(navigation.step(DOWN, 0.28), DOWN);
        assert_eq!(navigation.step(DOWN, 0.36), 0);
        assert_eq!(navigation.step(DOWN, 0.38), DOWN);
        assert_eq!(navigation.step(0, 0.4), 0);
        assert_eq!(navigation.step(UP, 0.41), UP);
    }
    #[test]
    fn hotplug_preserves_held_inputs_without_replaying_edges() {
        let mut pads = Gamepads::new();
        pads.settings = ControlsSettings::default();
        let held = SOUTH | KICK | START | LIGHT | LEFT | TRAINING_RETRY | TRAINING_NEXT;
        let first = pads.process([(held, true, 0), (0, false, 0)], 1, 0.0);
        assert!(first.confirm && first.inputs[0].light && first.training_retry);
        assert_eq!(first.unmapped, 1);
        let replacement = pads.process([(held, true, 1), (0, false, 0)], 2, 0.1);
        assert!(replacement.disconnected && replacement.inputs[0].left);
        assert!(!replacement.confirm && !replacement.inputs[0].light);
        assert!(!replacement.training_retry && !replacement.training_next && !replacement.left);
        let held_again = pads.process([(held, true, 1), (0, false, 0)], 0, 0.2);
        assert!(!held_again.confirm && !held_again.left);
        let disconnected = pads.process([(0, false, 2), (0, false, 0)], 1, 0.3);
        assert!(disconnected.disconnected);
        let reconnected = pads.process([(held, true, 2), (0, false, 0)], 0, 0.4);
        assert!(!reconnected.confirm && !reconnected.inputs[0].light && !reconnected.left);
        pads.process([(0, true, 2), (0, false, 0)], 0, 0.5);
        let pressed = pads.process([(held, true, 2), (0, false, 0)], 0, 0.6);
        assert!(pressed.confirm && pressed.inputs[0].light && pressed.training_next);
    }
    #[test]
    fn remapping_keeps_menu_confirm_back_physical_and_guard_held() {
        let mut pads = Gamepads::new();
        pads.settings = ControlsSettings::default();
        pads.settings
            .set_binding(ControlAction::Light as usize, PadButton::South);
        pads.settings
            .set_binding(ControlAction::Guard as usize, PadButton::East);
        let first = pads.process([(SOUTH, true, 0), (0, false, 0)], 0, 0.0);
        assert!(first.confirm && first.inputs[0].light && !first.inputs[0].kick);
        let second = pads.process([(SOLAR, true, 0), (0, false, 0)], 0, 0.1);
        assert!(second.menu_back && second.inputs[0].guard && !second.inputs[0].special);
        let held = pads.process([(SOLAR, true, 0), (0, false, 0)], 0, 0.2);
        assert!(held.inputs[0].guard && !held.menu_back);
    }
    #[test]
    fn capture_waits_for_release_ignores_reserved_buttons_and_consumes_edges() {
        let mut pads = Gamepads::new();
        pads.settings = ControlsSettings::default();
        pads.process([(SOUTH, true, 0), (0, false, 0)], 0, 0.0);
        pads.begin_capture();
        let held = pads.process([(SOUTH, true, 0), (0, false, 0)], 0, 0.1);
        assert!(held.captured.is_none() && !held.confirm && !held.inputs[0].kick);
        let reserved = pads.process([(START | BACK | UP, true, 0), (0, false, 0)], 0, 0.2);
        assert!(reserved.captured.is_none() && !reserved.pause && !reserved.up);
        assert!(reserved.back && reserved.menu_back);
        let captured = pads.process([(SOLAR, true, 0), (0, false, 0)], 0, 0.3);
        assert_eq!(captured.captured, Some(PadButton::East));
        assert!(!captured.menu_back && !captured.inputs[0].special);
        let held = pads.process([(SOLAR, true, 0), (0, false, 0)], 0, 0.4);
        assert!(!held.menu_back && !held.inputs[0].special);
        pads.begin_capture();
        let disconnected = pads.process([(0, false, 1), (0, false, 0)], 2, 0.5);
        assert!(disconnected.disconnected);
        assert_eq!(disconnected.unmapped, 2);
    }
    #[test]
    fn applying_mapping_never_replays_an_already_held_button() {
        let mut pads = Gamepads::new();
        pads.settings = ControlsSettings::default();
        pads.process([(LIGHT, true, 0), (0, false, 0)], 0, 0.0);
        let mut settings = ControlsSettings::default();
        settings.set_binding(ControlAction::Heavy as usize, PadButton::West);
        pads.configure(settings);
        let held = pads.process([(LIGHT, true, 0), (0, false, 0)], 0, 0.1);
        assert!(!held.inputs[0].heavy && !held.inputs[0].light);
        pads.process([(0, true, 0), (0, false, 0)], 0, 0.2);
        let fresh = pads.process([(LIGHT, true, 0), (0, false, 0)], 0, 0.3);
        assert!(fresh.inputs[0].heavy && !fresh.inputs[0].light);
    }
}
