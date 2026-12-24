import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";
import { test } from "node:test";

const source = readFileSync(new URL("../web/touch.js", import.meta.url), "utf8");
const LEFT = 1, RIGHT = 2, DOWN = 4, LIGHT = 16, PAUSE = 128, UP = 512, GUARD = 8192, ACTIVITY = 1 << 20;

function bridge({ coarse = true, points = 2, saved = null, savedShape = null, savedLayout = null, denied = false } = {}) {
  const elements = new Map(), windowListeners = new Map(), documentListeners = new Map();
  let writes = 0;
  const storage = new Map(saved === null ? [] : [["creator-fighter-core-touch", saved]]);
  if (savedShape !== null) storage.set("creator-fighter-core-touch-shape", savedShape);
  if (savedLayout !== null) storage.set("creator-fighter-core-touch-layout", savedLayout);
  class Element {
    constructor() {
      this.listeners = new Map(); this.children = []; this.style = new Proxy({
        setProperty: (key, value) => { this.style[key] = value; },
      }, { set: (object, key, value) => { writes++; object[key] = value; return true; } }); this.attributes = new Map();
      this.hidden = false; this.textContent = "";
      const classes = new Set();
      this.classList = { add: value => { writes++; classes.add(value); }, remove: value => { writes++; classes.delete(value); }, contains: value => classes.has(value) };
    }
    set innerHTML(value) { writes++; this.html = value; }
    get innerHTML() { return this.html; }
    set textContent(value) { writes++; this.text = value; }
    get textContent() { return this.text; }
    set hidden(value) { writes++; this.isHidden = value; }
    get hidden() { return this.isHidden; }
    set id(value) { this.name = value; elements.set(value, this); }
    appendChild(child) { this.children.push(child); }
    contains(node) { return this === node || this.children.some(child => child.contains(node)); }
    setAttribute(key, value) { writes++; this.attributes.set(key, value); }
    getAttribute(key) { return this.attributes.get(key); }
    getBoundingClientRect() { return { x: 14, y: 334, width: 132, height: 132, left: 14, top: 334, right: 146, bottom: 466 }; }
    addEventListener(type, callback) { this.listeners.set(type, callback); }
    setPointerCapture() {}
    focus() {}
  }
  const document = { head: new Element(), body: new Element(), hidden: false,
    createElement: () => new Element(), getElementById: id => elements.get(id),
    addEventListener: (type, callback) => documentListeners.set(type, callback) };
  const window = { innerWidth: 390, innerHeight: 844,
    matchMedia: () => ({ matches: coarse }), addEventListener: (type, callback) => windowListeners.set(type, callback) };
  const imports = { env: {} };
  vm.runInNewContext(source, { document, window, navigator: { maxTouchPoints: points },
    localStorage: { getItem: key => { if (denied) throw Error("denied"); return storage.get(key) ?? null; },
      setItem: (key, value) => { if (denied) throw Error("denied"); storage.set(key, value); } },
    miniquad_add_plugin: plugin => plugin.register_plugin(imports) });
  function pointer(name, type, id = 1, x = 80, y = 400, pointerType = "mouse") {
    let prevented = false, stopped = false;
    elements.get(`cf-touch-${name}`).listeners.get(type)?.({ pointerId: id, pointerType, clientX: x, clientY: y,
      preventDefault: () => { prevented = true; }, stopPropagation: () => { stopped = true; } });
    return { prevented, stopped };
  }
  return { poll: imports.env.cf_touch_poll, mode: imports.env.cf_touch_mode, setMode: imports.env.cf_touch_set_mode,
    shape: imports.env.cf_touch_shape, setShape: imports.env.cf_touch_set_shape,
    pointer, element: name => elements.get(name ? `cf-touch-${name}` : "cf-touch"), storage, window, writes: () => writes,
    event: type => windowListeners.get(type)?.(), visibility: hidden => { document.hidden = hidden; documentListeners.get("visibilitychange")(); } };
}

test("auto requires touch and coarse pointer, override persists and menus stay clear", () => {
  for (const [coarse, points, expected] of [[true, 2, true], [false, 2, false], [true, 0, false]]) {
    const b = bridge({ coarse, points });
    assert.equal(b.poll(0, 0, 1), 0);
    assert.equal(b.element("").hidden, true);
    b.poll(1, 0, 1);
    assert.equal(b.window.creatorFighterTouch.visible, expected);
    b.setMode(1); b.poll(1, 0, 1);
    assert.equal(b.window.creatorFighterTouch.visible, true);
    b.setMode(2); b.poll(1, 0, 1);
    assert.equal(b.window.creatorFighterTouch.visible, false);
    assert.equal(b.storage.get("creator-fighter-core-touch"), "2");
  }
  assert.equal(bridge({ saved: "1" }).mode(), 1);
  assert.equal(bridge({ saved: "nonsense" }).mode(), 0);
  const denied = bridge({ denied: true });
  assert.doesNotThrow(() => denied.setMode(1));
  assert.equal(denied.mode(), 1);
});

test("fixed dpad reacts immediately at the target, slides diagonally and returns through center", () => {
  const b = bridge(); b.poll(1, 0, 1);
  b.pointer("zone", "pointerdown", 1, 120, 400);
  assert.equal(b.poll(1, 0, 1) & ~ACTIVITY, RIGHT);
  b.pointer("zone", "pointermove", 1, 80, 400);
  assert.equal(b.poll(1, 0, 1) & ~ACTIVITY, 0);
  b.pointer("zone", "pointermove", 1, 40, 360);
  assert.equal(b.poll(1, 0, 1) & ~ACTIVITY, LEFT | UP);
  assert.equal(b.poll(1, 0, 1), LEFT);
  b.pointer("zone", "pointerup", 1, 40, 360);
  assert.equal(b.poll(1, 0, 1), 0);
  assert.equal(b.element("zone").getAttribute("data-directions"), "");
});

test("touch action controls use neutral text instead of artwork", () => {
  const b = bridge();
  for (const powerhouse of [false, true]) {
    b.poll(1, 0, 1, powerhouse);
    for (const [name, label] of [["light","L"],["kick","K"],["heavy","H"],
      ["special","S"],["special2","S2"],["guard","B"],["throw","T"]]) {
      assert.equal(b.element(name).textContent, label);
      assert.ok(!b.element(name).innerHTML?.includes("<svg"));
    }
  }
});

test("names stay accessible and only the latest held control has a visible hint", () => {
  const b = bridge(); b.poll(1, 0, 0, true);
  assert.equal(b.element("special").getAttribute("aria-label"), "Halterworp");
  assert.equal(b.element("special2").getAttribute("title"), "Kopstoot");
  assert.equal(b.element("hint").hidden, true);
  b.pointer("light", "pointerdown", 1);
  assert.equal(b.element("hint").textContent, "Stoot");
  b.pointer("kick", "pointerdown", 2);
  assert.equal(b.element("hint").textContent, "Trap");
  b.pointer("kick", "pointerup", 2);
  assert.equal(b.element("hint").textContent, "Stoot");
  b.pointer("light", "pointerup", 1);
  assert.equal(b.element("hint").hidden, true);
});

test("idle polls and unchanged held direction perform no presentation DOM writes", () => {
  const b = bridge();
  for (const fight of [false, true]) {
    b.poll(fight, 0, 1);
    const before = b.writes();
    for (let frame = 0; frame < 144; frame++) b.poll(fight, 0, 1);
    assert.equal(b.writes(), before);
  }
  b.pointer("zone", "pointerdown", 1, 120, 400); b.poll(1, 0, 1);
  const before = b.writes();
  b.pointer("zone", "pointermove", 1, 125, 400);
  for (let frame = 0; frame < 144; frame++) b.poll(1, 0, 1);
  assert.equal(b.writes(), before);
});

test("a focus or visibility round trip between polls restores the cached overlay", () => {
  const b = bridge(); b.poll(1, 0, 1);
  b.event("blur"); b.event("focus"); b.poll(1, 0, 1);
  assert.equal(b.element("").hidden, false);
  b.visibility(true); b.visibility(false); b.poll(1, 0, 1);
  assert.equal(b.element("").hidden, false);
  assert.equal(b.window.creatorFighterTouch.mask, 0);
});

test("fixed dpad supports all eight ways, deadzone and one jump edge", () => {
  const b = bridge(); b.poll(1, 0, 1);
  for (const [dx, dy, expected] of [[0, 0, 0], [10, 0, 0], [-40, 0, LEFT], [40, 0, RIGHT],
    [0, 40, DOWN], [0, -40, UP], [-40, -40, LEFT | UP], [40, -40, RIGHT | UP],
    [-40, 40, LEFT | DOWN], [40, 40, RIGHT | DOWN]]) {
    b.pointer("zone", "pointerdown", 1, 80 + dx, 400 + dy);
    assert.equal(b.poll(1, 0, 1) & ~ACTIVITY, expected);
    assert.equal(b.poll(1, 0, 1), expected & ~UP);
    b.pointer("zone", "pointerup");
  }
});

test("multitouch keeps movement, attacks and held block independent", () => {
  const b = bridge(); b.poll(1, 0, 1);
  b.pointer("zone", "pointerdown", 1); b.pointer("zone", "pointermove", 1, 120, 400);
  b.pointer("light", "pointerdown", 2); b.pointer("guard", "pointerdown", 3);
  b.pointer("guard", "pointerdown", 4);
  assert.equal(b.poll(1, 0, 1) & ~ACTIVITY, RIGHT | LIGHT | GUARD);
  assert.equal(b.poll(1, 0, 1), RIGHT | GUARD);
  b.pointer("guard", "pointerup", 3);
  assert.equal(b.poll(1, 0, 1), RIGHT | GUARD);
  b.pointer("light", "pointerup", 2); b.pointer("guard", "pointerup", 4);
  assert.equal(b.poll(1, 0, 1), RIGHT);
  b.pointer("zone", "pointerup", 1);
  assert.equal(b.poll(1, 0, 1), 0);
});

test("brief taps are queued until polling and normal lost capture cannot erase them", () => {
  const b = bridge(); b.poll(1, 0, 1);
  const down = b.pointer("light", "pointerdown");
  assert.deepEqual(down, { prevented: true, stopped: true });
  b.pointer("light", "pointerup");
  b.pointer("light", "lostpointercapture");
  assert.equal(b.poll(1, 0, 1) & ~ACTIVITY, LIGHT);
  assert.equal(b.poll(1, 0, 1), 0);
  const click = b.pointer("light", "click");
  assert.deepEqual(click, { prevented: true, stopped: true });
});

test("cancel and unexpected lost capture clear every held control and queued edge", () => {
  for (const cancel of ["pointercancel", "lostpointercapture"]) {
    const b = bridge(); b.poll(1, 0, 1);
    b.pointer("zone", "pointerdown", 1); b.pointer("zone", "pointermove", 1, 40, 360);
    b.pointer("light", "pointerdown", 2); b.pointer("guard", "pointerdown", 3);
    b.pointer("light", cancel, 2);
    assert.equal(b.poll(1, 0, 1), 0);
    assert.equal(b.window.creatorFighterTouch.pointers, 0);
    b.pointer("guard", "pointerup", 3);
    assert.equal(b.poll(1, 0, 1), 0);
  }
});

test("pause keeps only resume, scene exit clears edges, reentry starts neutral", () => {
  const b = bridge(); b.poll(1, 0, 1);
  b.pointer("pause", "pointerdown");
  assert.equal(b.poll(1, 0, 1) & ~ACTIVITY, PAUSE);
  assert.equal(b.poll(1, 1, 0), 0);
  assert.equal(b.element("pause").getAttribute("aria-label"), "Verder");
  assert.equal(b.element("actions").hidden, true);
  b.pointer("light", "pointerdown", 2);
  assert.equal(b.poll(1, 1, 0), 0);
  b.pointer("pause", "pointerdown", 3);
  assert.equal(b.poll(1, 1, 0) & ~ACTIVITY, PAUSE);
  b.poll(1, 0, 1); b.pointer("light", "pointerdown", 4);
  assert.equal(b.poll(0, 0, 1), 0);
  assert.equal(b.poll(1, 0, 1), 0);
  b.pointer("light", "pointerup", 4);
  assert.equal(b.poll(1, 0, 1), 0);
  assert.equal(b.element("light").getAttribute("aria-label"), "Punch");
});

test("opening the layout editor blocks a resume touch even before the next poll", () => {
  const b = bridge(); b.poll(1, 1, 1);
  b.pointer("layout", "click");
  b.pointer("pause", "pointerdown");
  assert.equal(b.poll(1, 1, 1), 0);
  assert.equal(b.element("editor").hidden, false);
  assert.equal(b.element("pause").hidden, true);
  b.poll(0, 0, 1);
  assert.equal(b.element("editor").hidden, true);
  assert.equal(b.storage.has("creator-fighter-core-touch-layout"), false);
});

test("the editor saves on a touch release inside Done without waiting for a click", () => {
  const b = bridge(); b.poll(1, 1, 1);
  b.pointer("layout", "click");
  b.poll(1, 1, 1);
  b.pointer("save-layout", "pointerdown", 2, 80, 400, "touch");
  b.pointer("save-layout", "pointerup", 2, 150, 470, "touch");
  assert.equal(b.storage.has("creator-fighter-core-touch-layout"), false);
  b.pointer("save-layout", "pointerdown", 3, 80, 400, "touch");
  b.pointer("save-layout", "pointerup", 3, 80, 400, "touch");
  b.poll(1, 1, 1);
  assert.equal(b.storage.get("creator-fighter-core-touch-layout"), "[[0,0],[0,0]]");
  assert.equal(b.element("editor").hidden, true);
});

test("stored layout accepts bounded fractions and safely falls back for corrupt data", () => {
  const b = bridge({ savedLayout: "[[0.25,1],[0.5,0]]" });
  assert.equal(b.element("move-rail").style["--reach-x"], "0.25");
  assert.equal(b.element("move-rail").style["--reach-y"], "1");
  assert.equal(b.element("attack-rail").style["--reach-x"], "0.5");
  for (const savedLayout of ["broken", "[[1,0],[0,2]]", "[[1,0],[0,null]]", "[[1,0],[0,\"1\"]]"]) {
    const fallback = bridge({ savedLayout });
    assert.equal(fallback.element("move-rail").style["--reach-x"], "0");
    assert.equal(fallback.element("attack-rail").style["--reach-y"], "0");
  }
});

test("blur, visibility loss and resize cancel input without reentry leakage", () => {
  for (const event of ["blur", "resize", "pagehide", "hidden"]) {
    const b = bridge(); b.poll(1, 0, 1);
    b.pointer("light", "pointerdown");
    if (event === "hidden") b.visibility(true); else b.event(event);
    assert.equal(b.poll(1, 0, 1), 0);
    b.event("focus"); b.visibility(false);
    assert.equal(b.poll(1, 0, 1), 0);
    b.pointer("light", "pointerdown", 2);
    assert.equal(b.poll(1, 0, 1) & ~ACTIVITY, LIGHT);
  }
});

test("mode changes cancel active pointers and all attack buttons remain single logical actions", () => {
  const b = bridge(); b.poll(1, 0, 1);
  for (const [name, expected] of [["light", 16], ["kick", 1024], ["heavy", 32], ["special", 64],
    ["special2", 2048], ["throw", 16384]]) {
    b.pointer(name, "pointerdown", 1);
    assert.equal(b.poll(1, 0, 1) & ~ACTIVITY, expected);
    assert.equal(b.poll(1, 0, 1), 0);
    b.pointer(name, "pointerup", 1);
  }
  b.pointer("light", "pointerdown"); b.setMode(2);
  assert.equal(b.poll(1, 0, 1), 0);
  b.setMode(1);
  assert.equal(b.poll(1, 0, 1), 0);
});

test('joystick is default, D-pad is persistent and changing shape releases every input', () => {
  const b=bridge(); assert.equal(b.shape(),0); b.poll(1,0,1);
  assert.equal(b.element('zone').getAttribute('data-shape'),'0');
  b.pointer('zone','pointerdown',1,120,400); b.pointer('guard','pointerdown',2);
  b.setShape(1); assert.equal(b.poll(1,0,1),0);
  assert.equal(b.shape(),1); assert.equal(b.storage.get('creator-fighter-core-touch-shape'),'1');
  assert.equal(b.element('zone').getAttribute('data-shape'),'1');
  assert.equal(b.element('thumb').style.transform,'translate(0px,0px)');
  assert.equal(bridge({savedShape:'1'}).shape(),1);
  for(const savedShape of ['garbage','2','-1','0.5']) assert.equal(bridge({savedShape}).shape(),0);
  const denied=bridge({denied:true}); assert.doesNotThrow(()=>denied.setShape(1)); assert.equal(denied.shape(),1);
  b.setShape(0); assert.equal(b.poll(1,0,1),0);
});

test('both shapes keep identical eight-way directions, deadzone and jump edges', () => {
  for(const shape of [0,1]) {
    const b=bridge(); b.setShape(shape); b.poll(1,0,1);
    for(const [dx,dy,expected] of [[0,0,0],[10,0,0],[-40,0,LEFT],[40,0,RIGHT],[0,40,DOWN],
      [0,-40,UP],[-40,-40,LEFT|UP],[40,-40,RIGHT|UP],[-40,40,LEFT|DOWN],[40,40,RIGHT|DOWN]]) {
      b.pointer('zone','pointerdown',1,80+dx,400+dy);
      assert.equal(b.poll(1,0,1)&~ACTIVITY,expected);
      assert.equal(b.poll(1,0,1),expected&~UP);
      b.pointer('zone','pointerup',1);
      assert.equal(b.poll(1,0,1),0);
    }
  }
});

test('joystick thumb clamps visual travel and recentres on release, blur and cancellation', () => {
  const b=bridge(); b.poll(1,0,1);
  for(const reset of ['pointerup','pointercancel','blur']) {
    b.pointer('zone','pointerdown',1,1080,400);
    assert.equal(b.element('thumb').style.transform,'translate(28px,0px)');
    assert.equal(b.poll(1,0,1)&~ACTIVITY,RIGHT);
    if(reset==='blur') { b.event('blur'); b.event('focus'); } else b.pointer('zone',reset,1);
    assert.equal(b.element('thumb').style.transform,'translate(0px,0px)');
    assert.equal(b.poll(1,0,1),0);
  }
});

test('joystick walking drift never becomes a jump and up must be deliberate', () => {
  const b=bridge();b.poll(1,0,1);
  for(const [dx,dy,expected] of [[20,-9,RIGHT],[40,-20,RIGHT],[0,-20,0],[0,-22,UP],[28,-28,RIGHT|UP],
    [-28,-28,LEFT|UP],[100,-20,RIGHT],[100,-34,RIGHT|UP],[-100,-34,LEFT|UP]]) {
    b.pointer('zone','pointerdown',1,80+dx,400+dy);
    assert.equal(b.poll(1,0,1)&~ACTIVITY,expected);
    b.pointer('zone','pointerup',1);
  }
  b.pointer('zone','pointerdown',1,80,370);assert.equal(b.poll(1,0,1)&~ACTIVITY,UP);
  for(const dy of [-25,-27,-25,-30]) {
    b.pointer('zone','pointermove',1,80,400+dy);
    assert.equal(b.poll(1,0,1)&UP,0,'Jitter near the jump threshold must not retrigger');
  }
  b.pointer('zone','pointermove',1,80,386);b.poll(1,0,1);
  b.pointer('zone','pointermove',1,80,372);assert.equal(b.poll(1,0,1)&UP,UP);
  b.pointer('zone','pointerup',1);
  b.setShape(1);b.poll(1,0,1);b.pointer('zone','pointerdown',1,100,391);
  assert.equal(b.poll(1,0,1)&~ACTIVITY,RIGHT|UP,'Classic D-pad jump remains unchanged');
});

test('joystick can jump after a long sideways drag without releasing or repeating', () => {
  for(const side of [-1,1]) {
    const b=bridge();b.poll(1,0,1);
    b.pointer('zone','pointerdown',1,80+100*side,400);
    assert.equal(b.poll(1,0,1)&UP,0);
    b.pointer('zone','pointermove',1,80+100*side,366);
    assert.equal(b.poll(1,0,1)&UP,UP);
    b.pointer('zone','pointermove',1,80+100*side,365);
    assert.equal(b.poll(1,0,1)&UP,0);
    b.pointer('zone','pointermove',1,80+100*side,386);b.poll(1,0,1);
    b.pointer('zone','pointermove',1,80+100*side,366);
    assert.equal(b.poll(1,0,1)&UP,UP);
  }
});
