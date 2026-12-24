import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";
import { test } from "node:test";

const source = readFileSync(new URL("../web/gamepads.js", import.meta.url), "utf8");
const bits = {
  left: 1, right: 2, down: 4, south: 8, light: 16, heavy: 32, solar: 64,
  start: 128, back: 256, up: 512, kick: 1024, club: 2048, taunt: 4096,
  guard: 8192, throw: 16384, retry: 32768, next: 65536,
};
function pad(index, options = {}) {
  return {
    index, id: `test pad ${index}`, connected: true, mapping: "standard",
    buttons: Array.from({ length: 17 }, () => ({ pressed: false })), axes: [0, 0],
    ...options,
  };
}
function bridge(extra = {}) {
  let pads = [];
  const imports = { env: {} };
  vm.runInNewContext(source, {
    navigator: { getGamepads: () => pads },
    miniquad_add_plugin: (plugin) => plugin.register_plugin(imports),
    ...extra,
  });
  return {
    set: (...next) => { pads = next; },
    mask: imports.env.cf_gamepad_mask,
    connected: imports.env.cf_gamepad_connected,
    generation: imports.env.cf_gamepad_generation,
    unmapped: imports.env.cf_gamepad_unmapped_count,
    family: imports.env.cf_gamepad_family,
    rumble: imports.env.cf_gamepad_rumble,
    rumbleSupported: imports.env.cf_gamepad_rumble_supported,
    stopRumble: imports.env.cf_gamepad_stop_rumble,
    load: imports.env.cf_controls_load,
    save: imports.env.cf_controls_save,
  };
}

test("standard slots remain stable and unmapped pads never claim a player", () => {
  const b = bridge();
  const unknown = pad(0, { mapping: "" });
  const first = pad(1);
  const second = pad(3);
  first.buttons[2].pressed = true;
  second.buttons[3].pressed = true;
  b.set(unknown, first, null, second);
  assert.equal(b.unmapped(), 1);
  assert.equal(b.mask(0), bits.light);
  assert.equal(b.mask(1), bits.heavy);
  const extra = pad(2);
  b.set(unknown, first, extra, second);
  assert.equal(b.mask(1), bits.heavy);
  first.connected = false;
  assert.equal(b.mask(0), 0);
  assert.equal(b.connected(0), 1);
  assert.equal(b.generation(0), 1);
  assert.equal(b.mask(1), bits.heavy);
  assert.equal(b.unmapped(), 1);
});

test("rumble routes by stable player slot, clamps values and stops on focus loss or replacement", async () => {
  const listeners = {}, calls = [], resets = [];
  const b = bridge({ window: { addEventListener: (type, callback) => { listeners[type] = callback; } } });
  const effect = index => ({ playEffect: (type, options) => { calls.push({ index, type, ...options }); return Promise.resolve(); },
    reset: () => { resets.push(index); return Promise.resolve(); } });
  b.set(pad(0, { vibrationActuator: effect(0) }), pad(1, { vibrationActuator: effect(1) }));
  assert.equal(b.rumbleSupported(1), 1);
  b.rumble(1, 2, -1, 900);
  assert.equal(calls.length, 1);
  assert.deepEqual(calls[0], { index: 1, type: "dual-rumble", startDelay: 0, duration: 500, weakMagnitude: 1, strongMagnitude: 0 });
  listeners.blur();
  assert.deepEqual(resets, [1]);
  b.rumble(0, 1, 1, 100);
  assert.equal(calls.length, 1);
  listeners.focus();
  b.rumble(0, NaN, 0.3, 70);
  assert.equal(calls.at(-1).weakMagnitude, 0);
  b.set(pad(0, { id: "new controller" }), pad(1));
  b.mask(0);
  assert.deepEqual(resets, [1, 0]);
  assert.equal(b.rumbleSupported(0), 0);
  b.rumble(0, 1, 1, 100);
  b.rumble(20, 1, 1, 100);
  await Promise.resolve();
});

test("pulse fallback, rejected effects and missing haptics are safe", async () => {
  const calls = [];
  const b = bridge();
  b.set(pad(0, { hapticActuators: [{ pulse: (strength, duration) => { calls.push([strength, duration]); return Promise.reject(Error("unsupported")); } }] }));
  b.rumble(0, 0.3, 0.7, 90);
  b.stopRumble();
  assert.deepEqual(calls, [[0.7, 90], [0, 0]]);
  b.set(pad(0, { id: "throws", vibrationActuator: { playEffect: () => { throw Error("denied"); } } }));
  assert.doesNotThrow(() => b.rumble(0, 1, 1, 10));
  await Promise.resolve();
});

test("control preferences use a separate bounded persistent storage key", () => {
  const values = new Map(), memory = { buffer: new ArrayBuffer(8192) };
  const b = bridge({ TextEncoder, TextDecoder, wasm_memory: memory,
    localStorage: { getItem: key => values.get(key), setItem: (key, value) => values.set(key, value) } });
  const json = '{"version":1,"settings":{"rumble":0}}';
  new Uint8Array(memory.buffer, 0, json.length).set(new TextEncoder().encode(json));
  assert.equal(b.save(0, json.length), 1);
  assert.equal(values.get("creator-fighter-core-controls"), json);
  assert.equal(b.load(4096, 1), 0);
  assert.equal(b.load(4096, 4096), json.length);
  assert.equal(new TextDecoder().decode(new Uint8Array(memory.buffer, 4096, json.length)), json);
  assert.equal(b.save(0, 4097), 0);
  const denied = bridge({ localStorage: { getItem: () => { throw Error("denied"); } } });
  assert.equal(denied.load(0, 4096), 0);
  assert.equal(denied.save(0, 2), 0);
});

test("disconnect, replacement and mapping changes invalidate generations and stick state", () => {
  const b = bridge();
  const first = pad(0, { axes: [0.4, 0] });
  b.set(first);
  assert.equal(b.mask(0), bits.right);
  first.axes[0] = 0.3;
  assert.equal(b.mask(0), bits.right);
  first.mapping = "";
  assert.equal(b.mask(0), 0);
  assert.equal(b.connected(0), 0);
  assert.equal(b.unmapped(), 1);
  assert.equal(b.generation(0), 1);
  assert.equal(b.generation(0), 1);
  first.mapping = "standard";
  assert.equal(b.mask(0), 0);
  first.axes[0] = 0.4;
  assert.equal(b.mask(0), bits.right);
  b.set(pad(0, { id: "replacement", axes: [0.3, 0] }));
  assert.equal(b.mask(0), 0);
  assert.equal(b.generation(0), 2);
  b.set(null);
  assert.equal(b.connected(0), 0);
  assert.equal(b.generation(0), 3);
  b.set(pad(0));
  assert.equal(b.connected(0), 1);
  assert.equal(b.generation(0), 3);
});

test("stick hysteresis, D-pad priority and opposing raw directions are preserved", () => {
  const b = bridge();
  const first = pad(0);
  b.set(first);
  for (const [value, expected] of [[0.2, 0], [0.36, bits.right], [0.3, bits.right],
    [0.24, 0], [-0.36, bits.left], [NaN, 0], [Infinity, 0]]) {
    first.axes[0] = value;
    assert.equal(b.mask(0), expected);
  }
  first.axes = [1, -1];
  first.buttons[14].pressed = true;
  first.buttons[13].pressed = true;
  assert.equal(b.mask(0), bits.left | bits.down);
  first.buttons[15].pressed = true;
  first.buttons[12].pressed = true;
  assert.equal(b.mask(0), bits.left | bits.right | bits.down | bits.up);
});

test("all standard buttons retain raw bits, including L3 and R3", () => {
  const b = bridge();
  const first = pad(0);
  b.set(first);
  const expected = [bits.south | bits.kick, bits.solar, bits.light, bits.heavy,
    bits.taunt, bits.club, bits.throw, bits.guard, bits.back, bits.start,
    bits.retry, bits.next, bits.up, bits.down, bits.left, bits.right, 0];
  for (let i = 0; i < expected.length; i++) {
    first.buttons.forEach((button, index) => { button.pressed = index === i; });
    assert.equal(b.mask(0), expected[i], `button ${i}`);
  }
});

test("missing browser API, sparse pads and bounded unknown count stay neutral", () => {
  const imports = { env: {} };
  vm.runInNewContext(source, {
    navigator: {}, miniquad_add_plugin: (plugin) => plugin.register_plugin(imports),
  });
  assert.equal(imports.env.cf_gamepad_mask(0), 0);
  assert.equal(imports.env.cf_gamepad_unmapped_count(), 0);
  const b = bridge();
  b.set(...Array.from({ length: 260 }, (_, index) => pad(index, { mapping: "" })));
  assert.equal(b.unmapped(), 255);
  assert.equal(b.connected(0), 0);
  assert.equal(b.connected(1), 0);
  b.set(null, null);
  assert.equal(b.unmapped(), 0);
});


test("controller prompt families are detected without changing mapped input", () => {
  const b = bridge();
  for (const [id, family] of [["Xbox One Controller", 1], ["054c-09cc-Wireless Controller", 2], ["DualSense Wireless Controller", 2], ["Generic Wireless Controller", 0]]) {
    const device = pad(0, { id });
    device.buttons[2].pressed = true;
    b.set(device);
    assert.equal(b.family(0), family);
    assert.equal(b.mask(0), bits.light);
  }
  b.set();
  assert.equal(b.family(0), 0);
});
