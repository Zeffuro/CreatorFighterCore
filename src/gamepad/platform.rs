#[cfg(not(target_arch = "wasm32"))]
pub(super) struct PlatformPads {
    gilrs: Option<gilrs::Gilrs>,
    slots: [Option<gilrs::GamepadId>; 2],
    directions: [(i8, i8); 2],
    generations: [u32; 2],
    effects: [Option<gilrs::ff::Effect>; 2],
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for PlatformPads {
    fn drop(&mut self) {
        self.stop_rumble();
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl PlatformPads {
    pub fn rumble_supported(&self, player: usize) -> bool {
        self.gilrs
            .as_ref()
            .and_then(|gilrs| self.slots[player].map(|id| gilrs.gamepad(id)))
            .is_some_and(|pad| pad.is_connected() && pad.is_ff_supported())
    }
    pub fn stop_rumble(&mut self) {
        for effect in &mut self.effects {
            if let Some(effect) = effect.take() {
                let _ = effect.stop();
            }
        }
    }
    pub fn rumble(&mut self, player: usize, weak: f32, strong: f32, duration_ms: u32) {
        use gilrs::ff::{BaseEffect, BaseEffectType, EffectBuilder, Repeat, Replay, Ticks};
        if let Some(effect) = self.effects[player].take() {
            let _ = effect.stop();
        }
        if duration_ms == 0 || (weak == 0.0 && strong == 0.0) {
            return;
        }
        let Some(id) = self.slots[player] else {
            return;
        };
        let Some(gilrs) = self.gilrs.as_mut() else {
            return;
        };
        let duration = Ticks::from_ms(duration_ms);
        let effect = EffectBuilder::new()
            .add_effect(BaseEffect {
                kind: BaseEffectType::Weak {
                    magnitude: (weak * f32::from(u16::MAX)) as u16,
                },
                scheduling: Replay {
                    play_for: duration,
                    ..Replay::default()
                },
                ..BaseEffect::default()
            })
            .add_effect(BaseEffect {
                kind: BaseEffectType::Strong {
                    magnitude: (strong * f32::from(u16::MAX)) as u16,
                },
                scheduling: Replay {
                    play_for: duration,
                    ..Replay::default()
                },
                ..BaseEffect::default()
            })
            .gamepads(&[id])
            .repeat(Repeat::For(duration))
            .finish(gilrs);
        if let Ok(effect) = effect {
            if effect.play().is_ok() {
                self.effects[player] = Some(effect);
            }
        }
    }
    pub fn family(&self, player: usize) -> super::PromptFamily {
        self.gilrs
            .as_ref()
            .and_then(|gilrs| self.slots[player].map(|id| gilrs.gamepad(id)))
            .map_or(super::PromptFamily::Generic, |pad| match pad.vendor_id() {
                Some(0x054c) => super::PromptFamily::PlayStation,
                Some(0x045e) => super::PromptFamily::Xbox,
                _ => super::PromptFamily::detect(pad.name()),
            })
    }
    pub fn unmapped(&self) -> u8 {
        0
    }
    pub fn new() -> Self {
        Self {
            gilrs: gilrs::Gilrs::new().ok(),
            slots: [None; 2],
            directions: [(0, 0); 2],
            generations: [0; 2],
            effects: [None, None],
        }
    }
    pub fn poll(&mut self) -> [(u32, bool, u32); 2] {
        use gilrs::{Axis, Button};
        let mut result = [(0, false, 0); 2];
        let Some(gilrs) = self.gilrs.as_mut() else {
            return result;
        };
        while gilrs.next_event().is_some() {}
        for (i, slot) in self.slots.iter_mut().enumerate() {
            if slot.is_some_and(|id| !gilrs.gamepad(id).is_connected()) {
                *slot = None;
                self.generations[i] = self.generations[i].wrapping_add(1);
                self.directions[i] = (0, 0);
                if let Some(effect) = self.effects[i].take() {
                    let _ = effect.stop();
                }
            }
        }
        for (id, _) in gilrs.gamepads() {
            if !self.slots.contains(&Some(id)) {
                if let Some(slot) = self.slots.iter_mut().find(|slot| slot.is_none()) {
                    *slot = Some(id);
                }
            }
        }
        for (i, slot) in self.slots.iter().enumerate() {
            let Some(id) = slot else {
                self.directions[i] = (0, 0);
                continue;
            };
            let pad = gilrs.gamepad(*id);
            let x = super::axis_direction(pad.value(Axis::LeftStickX), self.directions[i].0);
            let y = super::axis_direction(pad.value(Axis::LeftStickY), self.directions[i].1);
            self.directions[i] = (x, y);
            let dpad_x = pad.is_pressed(Button::DPadLeft) || pad.is_pressed(Button::DPadRight);
            let dpad_y = pad.is_pressed(Button::DPadDown) || pad.is_pressed(Button::DPadUp);
            let mut mask = 0;
            let mut set = |pressed: bool, bit| {
                if pressed {
                    mask |= bit;
                }
            };
            set(
                pad.is_pressed(Button::DPadLeft) || (!dpad_x && x < 0),
                super::LEFT,
            );
            set(
                pad.is_pressed(Button::DPadRight) || (!dpad_x && x > 0),
                super::RIGHT,
            );
            set(
                pad.is_pressed(Button::DPadDown) || (!dpad_y && y < 0),
                super::DOWN,
            );
            set(
                pad.is_pressed(Button::DPadUp) || (!dpad_y && y > 0),
                super::UP,
            );
            set(pad.is_pressed(Button::South), super::SOUTH | super::KICK);
            set(pad.is_pressed(Button::West), super::LIGHT);
            set(pad.is_pressed(Button::North), super::HEAVY);
            set(pad.is_pressed(Button::East), super::SOLAR);
            set(pad.is_pressed(Button::Start), super::START);
            set(pad.is_pressed(Button::Select), super::BACK);
            set(pad.is_pressed(Button::RightTrigger), super::SOLAR_CLUB);
            set(pad.is_pressed(Button::LeftTrigger), super::TAUNT);
            set(pad.is_pressed(Button::RightTrigger2), super::GUARD);
            set(pad.is_pressed(Button::LeftTrigger2), super::THROW);
            set(pad.is_pressed(Button::LeftThumb), super::TRAINING_RETRY);
            set(pad.is_pressed(Button::RightThumb), super::TRAINING_NEXT);
            result[i] = (mask, true, self.generations[i]);
        }
        result
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) struct PlatformPads;
#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "env")]
extern "C" {
    fn cf_gamepad_mask(player: u32) -> u32;
    fn cf_gamepad_connected(player: u32) -> u32;
    fn cf_gamepad_generation(player: u32) -> u32;
    fn cf_gamepad_unmapped_count() -> u32;
    fn cf_gamepad_family(player: u32) -> u32;
    fn cf_gamepad_rumble_supported(player: u32) -> u32;
    fn cf_gamepad_rumble(player: u32, weak: f32, strong: f32, duration_ms: u32);
    fn cf_gamepad_stop_rumble();
}
#[cfg(target_arch = "wasm32")]
impl PlatformPads {
    pub fn rumble_supported(&self, player: usize) -> bool {
        unsafe { cf_gamepad_rumble_supported(player as u32) != 0 }
    }
    pub fn rumble(&mut self, player: usize, weak: f32, strong: f32, duration_ms: u32) {
        unsafe { cf_gamepad_rumble(player as u32, weak, strong, duration_ms) }
    }
    pub fn stop_rumble(&mut self) {
        unsafe { cf_gamepad_stop_rumble() }
    }
    pub fn family(&self, player: usize) -> super::PromptFamily {
        super::PromptFamily::from_code(unsafe { cf_gamepad_family(player as u32) })
    }
    pub fn unmapped(&self) -> u8 {
        unsafe { cf_gamepad_unmapped_count().min(u8::MAX as u32) as u8 }
    }
    pub fn new() -> Self {
        Self
    }
    pub fn poll(&mut self) -> [(u32, bool, u32); 2] {
        std::array::from_fn(|i| unsafe {
            (
                cf_gamepad_mask(i as u32),
                cf_gamepad_connected(i as u32) != 0,
                cf_gamepad_generation(i as u32),
            )
        })
    }
}
