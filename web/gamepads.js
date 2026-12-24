"use strict";
(() => {
  const slots = [null, null];
  const directions = [[0, 0], [0, 0]];
  const generations = [0, 0];
  const identities = [null, null];
  const activeEffects = [null, null];
  let unfocused = false;
  let unmapped = 0;
  function settle(operation) {
    try { Promise.resolve(operation()).catch(() => {}); } catch {}
  }
  function stopSlot(player) {
    const actuator = activeEffects[player];
    activeEffects[player] = null;
    if (actuator?.reset) settle(() => actuator.reset());
    else if (actuator?.pulse) settle(() => actuator.pulse(0, 0));
  }
  function stopRumble() { stopSlot(0); stopSlot(1); }
  function actuator(pad) {
    const vibration = pad?.vibrationActuator;
    if (vibration?.playEffect && (!Array.isArray(vibration.effects) || vibration.effects.includes("dual-rumble"))) return vibration;
    return pad?.hapticActuators?.find(item => item?.pulse) || null;
  }
  function rumble(player, weak, strong, duration) {
    if (player !== 0 && player !== 1) return;
    const pad = poll()[player];
    const effect = actuator(pad);
    stopSlot(player);
    if (!effect || unfocused || (typeof document !== "undefined" && document.hidden)) return;
    const bound = value => Number.isFinite(value) ? Math.min(1, Math.max(0, value)) : 0;
    const weakMagnitude = bound(weak), strongMagnitude = bound(strong);
    const durationMs = Number.isFinite(duration) ? Math.min(500, Math.max(0, duration)) : 0;
    if (!durationMs || !(weakMagnitude || strongMagnitude)) return;
    activeEffects[player] = effect;
    if (effect.playEffect) settle(() => effect.playEffect("dual-rumble", {
      startDelay: 0, duration: durationMs, weakMagnitude, strongMagnitude,
    }));
    else settle(() => effect.pulse(Math.max(weakMagnitude, strongMagnitude), durationMs));
  }
  if (typeof window !== "undefined") {
    window.addEventListener("blur", () => { unfocused = true; stopRumble(); });
    window.addEventListener("focus", () => { unfocused = false; });
    window.addEventListener("gamepaddisconnected", stopRumble);
    window.addEventListener("pagehide", stopRumble);
  }
  if (typeof document !== "undefined") {
    document.addEventListener("visibilitychange", () => { if (document.hidden) stopRumble(); });
  }
  function axisDirection(value, previous) {
    const direction = value > 0 ? 1 : -1;
    const threshold = direction === previous ? 0.25 : 0.35;
    return Number.isFinite(value) && Math.abs(value) >= threshold ? direction : 0;
  }
  function poll() {
    const pads = navigator.getGamepads ? [...navigator.getGamepads()] : [];
    unmapped = Math.min(255, pads.filter((pad) => pad?.connected && pad.mapping !== "standard").length);
    for (let i = 0; i < 2; i++) {
      const pad = pads[slots[i]];
      if (slots[i] !== null && (!pad?.connected || pad.mapping !== "standard" || pad.id !== identities[i])) {
        stopSlot(i);
        slots[i] = null;
        identities[i] = null;
        directions[i] = [0, 0];
        generations[i] = (generations[i] + 1) >>> 0;
      }
    }
    for (const pad of pads) {
      if (!pad?.connected || pad.mapping !== "standard" || slots.includes(pad.index)) continue;
      const vacant = slots.indexOf(null);
      if (vacant !== -1) {
        slots[vacant] = pad.index;
        identities[vacant] = pad.id;
      }
    }
    return slots.map((index) => index === null ? null : pads[index]);
  }
  function mask(player) {
    const pad = poll()[player];
    if (!pad) return 0;
    const button = (i) => !!pad.buttons[i]?.pressed;
    const x = axisDirection(pad.axes[0], directions[player][0]);
    const y = axisDirection(pad.axes[1], directions[player][1]);
    directions[player] = [x, y];
    const dpadX = button(14) || button(15);
    const dpadY = button(12) || button(13);
    let bits = 0;
    if (button(14) || (!dpadX && x < 0)) bits |= 1;
    if (button(15) || (!dpadX && x > 0)) bits |= 2;
    if (button(13) || (!dpadY && y > 0)) bits |= 4;
    if (button(0)) bits |= 8 | 1024;
    if (button(2)) bits |= 16;
    if (button(3)) bits |= 32;
    if (button(1)) bits |= 64;
    if (button(9)) bits |= 128;
    if (button(8)) bits |= 256;
    if (button(12) || (!dpadY && y < 0)) bits |= 512;
    if (button(5)) bits |= 2048;
    if (button(4)) bits |= 4096;
    if (button(7)) bits |= 8192;
    if (button(6)) bits |= 16384;
    if (button(10)) bits |= 32768;
    if (button(11)) bits |= 65536;
    return bits;
  }
  miniquad_add_plugin({
    name: "creator_fighter_gamepads", version: 1,
    register_plugin(imports) {
      imports.env.cf_gamepad_mask = mask;
      imports.env.cf_gamepad_connected = (player) => poll()[player] ? 1 : 0;
      imports.env.cf_gamepad_generation = (player) => { poll(); return generations[player]; };
      imports.env.cf_gamepad_family = (player) => {
        const id = (poll()[player]?.id || "").toLowerCase();
        if (["dualsense", "dualshock", "playstation", "054c", "sony"].some(part => id.includes(part))) return 2;
        if (["xbox", "xinput", "045e", "microsoft"].some(part => id.includes(part))) return 1;
        return 0;
      };
      imports.env.cf_gamepad_unmapped_count = () => { poll(); return unmapped; };
      imports.env.cf_gamepad_rumble_supported = (player) => actuator(poll()[player]) ? 1 : 0;
      imports.env.cf_gamepad_rumble = rumble;
      imports.env.cf_gamepad_stop_rumble = stopRumble;
      imports.env.cf_controls_load = (pointer, capacity) => {
        try {
          const bytes = new TextEncoder().encode(localStorage.getItem("creator-fighter-core-controls") || "");
          if (bytes.length > capacity) return 0;
          new Uint8Array(wasm_memory.buffer, pointer, bytes.length).set(bytes);
          return bytes.length;
        } catch { return 0; }
      };
      imports.env.cf_controls_save = (pointer, length) => {
        try {
          if (length > 4096) return 0;
          localStorage.setItem("creator-fighter-core-controls", new TextDecoder("utf-8", { fatal: true })
            .decode(new Uint8Array(wasm_memory.buffer, pointer, length)));
          return 1;
        } catch { return 0; }
      };
    }
  });
})();
