"use strict";
(() => {
  const LEFT = 1, RIGHT = 2, DOWN = 4, UP = 512, GUARD = 8192, PAUSE = 128, ACTIVITY = 1 << 20;
  const buttons = [["light", 16, "Punch", "Stoot"], ["kick", 1024, "Kick", "Trap"],
    ["heavy", 32, "Heavy", "Zwaar"], ["special", 64, "Special", "Speciaal"],
    ["special2", 2048, "Finisher", "Finisher"], ["guard", GUARD, "Block", "Blok"],
    ["throw", 16384, "Throw", "Worp"]];
  // Text-only action controls; a downstream game may supply its own artwork.
  const actionLabels = {light: "L", kick: "K", heavy: "H", special: "S", special2: "S2", guard: "B", throw: "T"};
  const pointers = new Map(), elements = new Map();
  let mode = 0, shape = 0, fight = false, paused = false, english = true, visible = false, unfocused = false;
  let pending = 0, direction = 0, activity = false, dpadPointer = null, jumpArmed = true, center = [0, 0];
  let root, dpad, thumb, actions, pause, hint, orientation, presentation = "";
  let layoutButton, editor, editorText, resetLayout, saveLayout;
  const rails = [], groups = [], handles = [];
  const layoutKey = "creator-fighter-core-touch-layout";
  const defaultLayout = () => [[0, 0], [0, 0]];
  let layout = defaultLayout(), draft = null, drag = null;
  try { const saved = Number(localStorage.getItem("creator-fighter-core-touch")); if ([0, 1, 2].includes(saved)) mode = saved; } catch {}
  try { const saved = Number(localStorage.getItem("creator-fighter-core-touch-shape")); if ([0, 1].includes(saved)) shape = saved; } catch {}
  try {
    const saved = JSON.parse(localStorage.getItem(layoutKey));
    if (Array.isArray(saved) && saved.length === 2 && saved.every(pair =>
      Array.isArray(pair) && pair.length === 2 && pair.every(n => Number.isFinite(n) && n >= 0 && n <= 1))) layout = saved;
  } catch {}
  function moveThumb(dx, dy) {
    if (!thumb) return;
    const length = Math.hypot(dx, dy), scale = length > 28 ? 28 / length : 1;
    const transform = `translate(${Math.round(dx * scale * 10) / 10}px,${Math.round(dy * scale * 10) / 10}px)`;
    if (thumb.style.transform !== transform) thumb.style.transform = transform;
  }
  function auto() { return navigator.maxTouchPoints > 0 && !!window.matchMedia?.("(pointer: coarse)").matches; }
  function clear() {
    pointers.clear(); pending = 0; direction = 0; activity = false; dpadPointer = null; jumpArmed = true; drag = null;
    if (dpad) dpad.setAttribute("data-directions", "");
    moveThumb(0, 0);
    if (hint) hint.hidden = true;
    for (const element of elements.values()) element.classList.remove("held");
  }
  function eligible() { return !unfocused && !document.hidden && (mode === 1 || (mode === 0 && auto())); }
  function consume(event) { event.preventDefault(); event.stopPropagation(); }
  function capture(element, event) { try { element.setPointerCapture(event.pointerId); } catch {} }
  function showHint() {
    const bit = [...pointers.values()].at(-1);
    if (hint.hidden !== (bit === undefined)) hint.hidden = bit === undefined;
    if (bit !== undefined) {
      const label = (bit === 0 ? dpad : elements.get(bit)).getAttribute("aria-label");
      if (hint.textContent !== label) hint.textContent = label;
    }
  }
  function placeGroup([x, y], i) {
    rails[i].style.setProperty("--reach-x", String(x));
    rails[i].style.setProperty("--reach-y", String(y));
  }
  function placeLayout() { (draft || layout).forEach(placeGroup); }
  function finishLayout(save) {
    if (save) {
      layout = draft;
      try { localStorage.setItem(layoutKey, JSON.stringify(layout)); } catch {}
    }
    draft = null; drag = null; placeLayout(); presentation = "";
  }
  function roomToMove(i) {
    const rail = rails[i].getBoundingClientRect(), group = groups[i].getBoundingClientRect();
    return [rail.width - group.width, rail.height - group.height];
  }
  function shiftGroup(i, origin, travel, dx, dy) {
    draft[i] = [i === 0 ? dx : -dx, -dy].map((delta, axis) => travel[axis] <= 0 ? origin[axis]
      : Math.max(0, Math.min(1, origin[axis] + delta / travel[axis])));
    placeGroup(draft[i], i);
  }
  function layoutHandle(group, i) {
    const handle = makeButton(`cf-touch-drag-${i}`, group);
    handle.classList.add("layout-handle");
    handle.addEventListener("pointerdown", event => {
      consume(event);
      if (!draft || drag || event.button !== 0) return;
      capture(handle, event);
      drag = { id: event.pointerId, i, x: event.clientX, y: event.clientY, origin: draft[i], travel: roomToMove(i) };
    });
    handle.addEventListener("pointermove", event => {
      if (drag?.id !== event.pointerId || drag.i !== i) return;
      consume(event);
      shiftGroup(i, drag.origin, drag.travel, event.clientX - drag.x, event.clientY - drag.y);
    });
    for (const type of ["pointerup", "pointercancel", "lostpointercapture"]) {
      handle.addEventListener(type, event => {
        if (drag?.id !== event.pointerId || drag.i !== i) return;
        if (type !== "pointerup") { draft[i] = drag.origin; placeGroup(draft[i], i); }
        drag = null;
      });
    }
    handle.addEventListener("keydown", event => {
      const delta = { ArrowLeft: [-8, 0], ArrowRight: [8, 0], ArrowUp: [0, -8], ArrowDown: [0, 8] }[event.key];
      if (!draft || !delta) return;
      consume(event); shiftGroup(i, draft[i], roomToMove(i), ...delta);
    });
    return handle;
  }
  function moveDpad(event) {
    let dx = event.clientX - center[0], dy = event.clientY - center[1];
    const length = Math.hypot(dx, dy), old = direction;
    if (shape === 0) moveThumb(dx, dy);
    direction = 0;
    if (length > 12) {
      if (dx < -length * 0.38) direction |= LEFT;
      if (dx > length * 0.38) direction |= RIGHT;
      if (dy > length * 0.38) direction |= DOWN;
      if (shape === 1 && dy < -length * 0.38) direction |= UP;
    }
    if (shape === 0) {
      if (dy >= -14) jumpArmed = true;
      if (dy <= -22 && -dy >= Math.min(Math.abs(dx), 56) * 0.6) {
        direction |= UP;
        if (jumpArmed) pending |= UP;
        jumpArmed = false;
      }
    } else if ((direction & UP) && !(old & UP)) pending |= UP;
    if (direction !== old) dpad.setAttribute("data-directions", [[LEFT,"left"], [RIGHT,"right"], [DOWN,"down"], [UP,"up"]]
      .filter(([bit]) => direction & bit).map(([,name]) => name).join(" "));
    activity = true;
  }
  function release(event, canceled) {
    if (!pointers.has(event.pointerId)) return;
    consume(event);
    if (canceled) { clear(); return; }
    const bit = pointers.get(event.pointerId);
    pointers.delete(event.pointerId);
    if (dpadPointer === event.pointerId) {
      dpadPointer = null; direction = 0; jumpArmed = true; dpad.setAttribute("data-directions", "");
      moveThumb(0, 0);
    }
    if (![...pointers.values()].includes(bit)) elements.get(bit)?.classList.remove("held");
    showHint();
  }
  function listen(element, bit) {
    element.addEventListener("pointerdown", event => {
      consume(event);
      if (!visible || !eligible() || draft || (paused && bit !== PAUSE) || pointers.has(event.pointerId)) return;
      capture(element, event); pointers.set(event.pointerId, bit); activity = true;
      if (bit === 0) {
        if (dpadPointer !== null) { pointers.delete(event.pointerId); return; }
        dpadPointer = event.pointerId;
        const bounds = element.getBoundingClientRect();
        center = [bounds.x + bounds.width / 2, bounds.y + bounds.height / 2];
        moveDpad(event);
      } else {
        if (bit !== GUARD) pending |= bit;
        element.classList.add("held");
      }
      showHint();
    });
    element.addEventListener("pointermove", event => {
      if (dpadPointer === event.pointerId) { consume(event); moveDpad(event); }
    });
    element.addEventListener("pointerup", event => release(event, false));
    element.addEventListener("pointercancel", event => release(event, true));
    element.addEventListener("lostpointercapture", event => release(event, true));
    element.addEventListener("contextmenu", consume);
    element.addEventListener("click", consume);
  }
  function make(tag, id, parent) {
    const element = document.createElement(tag); element.id = id;
    parent.appendChild(element); return element;
  }
  function makeButton(id, parent) {
    const button = make("button", id, parent);
    button.type = "button"; return button;
  }
  function layoutAction(button, run) {
    let touch = null;
    button.addEventListener("pointerdown", event => {
      if (event.pointerType === "touch") touch = event.pointerId;
    });
    for (const type of ["pointerup", "pointercancel", "lostpointercapture"]) {
      button.addEventListener(type, event => {
        if (event.pointerId !== touch) return;
        touch = null;
        if (type !== "pointerup") return;
        const { left, top, right, bottom } = button.getBoundingClientRect();
        if (event.clientX >= left && event.clientX <= right && event.clientY >= top && event.clientY <= bottom) {
          consume(event); run();
        }
      });
    }
    button.addEventListener("click", event => {
      consume(event);
      if (event.pointerType !== "touch") run();
    });
  }
  function buildEditor() {
    layoutButton = makeButton("cf-touch-layout", root);
    layoutAction(layoutButton, () => {
      if (!visible || !paused || draft) return;
      clear(); draft = layout.slice();
    });
    editor = make("div", "cf-touch-editor", root);
    editor.hidden = true;
    editorText = make("span", "cf-touch-editor-help", editor);
    resetLayout = makeButton("cf-touch-reset-layout", editor);
    layoutAction(resetLayout, () => {
      if (draft) { drag = null; draft = defaultLayout(); placeLayout(); }
    });
    saveLayout = makeButton("cf-touch-save-layout", editor);
    layoutAction(saveLayout, () => { if (draft) finishLayout(true); });
    document.addEventListener("keydown", event => {
      if (!draft || event.key !== "Tab") return;
      consume(event);
      const controls = [...handles, resetLayout, saveLayout];
      const step = event.shiftKey ? -1 : 1;
      const index = controls.indexOf(document.activeElement);
      const current = index < 0 && event.shiftKey ? 0 : index;
      controls[(current + step + controls.length) % controls.length].focus({ preventScroll: true });
    }, true);
    root.addEventListener("keydown", event => {
      if (!draft) return;
      event.stopPropagation();
      if (event.key === "Escape") { event.preventDefault(); finishLayout(false); }
    });
    root.addEventListener("keyup", event => {
      if (!draft && event.target !== layoutButton) return;
      // Miniquad receives key releases on the canvas, even for keys held before editing.
      document.getElementById("glcanvas")?.onkeyup?.(event);
      event.stopPropagation();
    });
    root.addEventListener("pointerdown", event => {
      if (draft && !event.target.closest("button")) consume(event);
    });
    root.addEventListener("contextmenu", event => { if (draft) consume(event); });
    root.addEventListener("click", event => { if (draft) consume(event); });
  }
  function build() {
    const style = make("style", "cf-touch-style", document.head);
    style.textContent = `
#cf-touch {position:fixed;inset:0;z-index:8;pointer-events:none;user-select:none;-webkit-user-select:none;font:600 12px monospace}
#cf-touch[hidden] {display:none!important}
#cf-touch [hidden] {display:none!important}
#cf-touch button {box-sizing:border-box;width:44px;height:44px;min-width:44px;min-height:44px;padding:0;border:2px solid #dfbb6b;border-radius:50%;background:#14253499;color:#fff6dc;font:inherit;touch-action:none;pointer-events:auto;box-shadow:1px 2px #0006;display:grid;place-items:center}
#cf-touch button.held {background:#816029f0;border-color:#fff1b7}
#cf-touch button svg {width:24px;height:24px;pointer-events:none}
#cf-touch-playfield {--move-size:112px;--action-width:184px;--action-height:164px;position:absolute;
 inset:max(80px,calc(env(safe-area-inset-top) + 68px)) max(8px,calc(env(safe-area-inset-right) + 8px))
 max(14px,calc(env(safe-area-inset-bottom) + 8px)) max(8px,calc(env(safe-area-inset-left) + 8px));
 display:grid;grid-template-columns:minmax(var(--move-size),1fr) minmax(var(--action-width),1fr);gap:8px;align-items:end}
.cf-touch-rail {position:relative;width:min(100%,288px);height:min(100%,266px)}
#cf-touch-attack-rail {justify-self:end}
#cf-touch-actions {position:absolute;right:calc((100% - var(--action-width)) * var(--reach-x,0));
 bottom:calc(max(0px,100% - var(--action-height)) * var(--reach-y,0));width:var(--action-width);height:var(--action-height)}
#cf-touch-actions button:not(.layout-handle) {position:absolute;transform:translate(-50%,-50%)}
#cf-touch-light {left:150px;top:132px;width:64px!important;height:64px!important;border-width:3px!important}
#cf-touch-light svg {width:36px!important;height:36px!important}
#cf-touch-kick {left:82px;top:132px;width:56px!important;height:56px!important}
#cf-touch-heavy {left:84px;top:68px;width:52px!important;height:52px!important}
#cf-touch-guard {left:150px;top:66px;width:56px!important;height:56px!important;border-color:#fff0be!important}
#cf-touch-special {left:22px;top:24px}
#cf-touch-special2 {left:22px;top:80px}
#cf-touch-throw {left:22px;top:136px}
#cf-touch-zone {position:absolute;left:calc((100% - var(--move-size)) * var(--reach-x,0));
 bottom:calc(max(0px,100% - var(--move-size)) * var(--reach-y,0));width:var(--move-size);height:var(--move-size);touch-action:none;pointer-events:auto}
#cf-touch-dpad {width:100%;height:100%;pointer-events:none;filter:drop-shadow(1px 2px #0006)}
#cf-touch-zone[data-shape="0"] {border-radius:50%}
#cf-touch-zone[data-shape="0"] #cf-touch-dpad,#cf-touch-zone[data-shape="1"] #cf-touch-stick {display:none}
#cf-touch-stick {position:absolute;inset:0;box-sizing:border-box;border:2px solid #dfbb6b;border-radius:50%;background:#14253466;box-shadow:1px 2px #0006;pointer-events:none}
#cf-touch-thumb {position:absolute;left:calc(50% - 20px);top:calc(50% - 20px);width:40px;height:40px;box-sizing:border-box;border:2px solid #fff0be;border-radius:50%;background:#dfbb6b99;pointer-events:none}
#cf-touch-stick::after {content:"";position:absolute;left:calc(50% - 7px);top:6px;border-left:7px solid transparent;border-right:7px solid transparent;border-bottom:8px solid #dfbb6b;pointer-events:none}
#cf-touch-zone[data-directions]:not([data-directions=""]) #cf-touch-thumb {background:#dfbb6bcc}
#cf-touch-dpad .arrow {fill:#dfbb6b}
#cf-touch-zone[data-directions~=up] .up,#cf-touch-zone[data-directions~=right] .right,#cf-touch-zone[data-directions~=down] .down,#cf-touch-zone[data-directions~=left] .left {fill:#fff1b7}
#cf-touch-pause {position:absolute;top:max(10px,env(safe-area-inset-top));right:max(12px,env(safe-area-inset-right));width:48px!important;height:48px!important}
#cf-touch-hint {position:absolute;right:0;bottom:calc(100% + 6px);padding:4px 8px;border:1px solid #dfbb6b;background:#142534ed;color:#fff6dc;white-space:nowrap;pointer-events:none}
#cf-touch-orientation {position:absolute;top:calc(max(12px,env(safe-area-inset-top)) + 56px);left:50%;transform:translateX(-50%);max-width:calc(100% - 24px);font-size:10px;line-height:14px;color:#fff6dc;background:#142534d9;padding:4px 6px;text-align:center;pointer-events:none}
@media(orientation:landscape) {#cf-touch-orientation {display:none}}
@media(orientation:landscape) and (min-width:480px) {
 #cf-touch-playfield {left:calc(env(safe-area-inset-left) + 22px);right:calc(env(safe-area-inset-right) + 22px);bottom:calc(env(safe-area-inset-bottom) + 20px)}
}
@media(max-width:359px) {#cf-touch-playfield {--move-size:100px}}
#cf-touch #cf-touch-layout,#cf-touch-editor button {width:auto;height:48px;padding:0 12px;border-radius:8px;background:#142534f2}
#cf-touch-layout {position:absolute;top:max(10px,env(safe-area-inset-top));right:calc(max(12px,env(safe-area-inset-right)) + 120px)}
#cf-touch[data-editing="true"] {z-index:11;pointer-events:auto;touch-action:none;background:#091521b3}
#cf-touch-editor {position:absolute;top:max(10px,env(safe-area-inset-top));left:max(8px,env(safe-area-inset-left));right:max(8px,env(safe-area-inset-right));
 z-index:2;display:flex;align-items:center;gap:8px;padding:4px 6px 4px 12px;border:1px solid #b39354;border-radius:10px;background:#142534;color:#fff6dc}
#cf-touch-editor-help {flex:1;line-height:1.3}
#cf-touch #cf-touch-save-layout {background:#e6bf69;color:#17232c;border-color:#ffe6a0}
#cf-touch .layout-handle {position:absolute;inset:0;width:100%;height:100%;z-index:1;border:1px dashed #ffe6a0;
 border-radius:12px;background:#dfbb6b18;box-shadow:none;cursor:grab}
#cf-touch .layout-handle:active {cursor:grabbing;background:#dfbb6b38}
`;
    root = make("div", "cf-touch", document.body); root.hidden = true;
    const playfield = make("div", "cf-touch-playfield", root);
    rails.push(make("div", "cf-touch-move-rail", playfield), make("div", "cf-touch-attack-rail", playfield));
    for (const rail of rails) rail.classList.add("cf-touch-rail");
    const zone = make("div", "cf-touch-zone", rails[0]); zone.setAttribute("aria-label", "Move and jump"); listen(zone, 0);
    dpad = zone;
    zone.setAttribute("data-shape", String(shape));
    const stick = make("div", "cf-touch-stick", zone);
    thumb = make("div", "cf-touch-thumb", stick); moveThumb(0, 0);
    const cross = make("div", "cf-touch-dpad", zone);
    cross.innerHTML = `<svg viewBox="0 0 132 132" shape-rendering="crispEdges" aria-hidden="true"><path d="M46 2H86V46H130V86H86V130H46V86H2V46H46Z" fill="#14253480" stroke="#dfbb6b" stroke-width="2"/>${["up","right","down","left"].map((name, i) => `<path class="arrow ${name}" d="M60 28H72V20H78L66 8 54 20H60Z" transform="rotate(${i * 90} 66 66)"/>`).join("")}<path d="M60 60H72V72H60Z" fill="#314a5c"/></svg>`;
    actions = make("div", "cf-touch-actions", rails[1]);
    for (const [name, bit, label] of buttons) {
      const button = makeButton(`cf-touch-${name}`, actions);
      button.setAttribute("aria-label", label); elements.set(bit, button); listen(button, bit);
    }
    pause = makeButton("cf-touch-pause", root); elements.set(PAUSE, pause); listen(pause, PAUSE);
    hint = make("div", "cf-touch-hint", actions); hint.hidden = true; hint.setAttribute("role", "status");
    orientation = make("div", "cf-touch-orientation", root);
    groups.push(zone, actions);
    groups.forEach((group, i) => { handles.push(layoutHandle(group, i)); });
    buildEditor(); placeLayout();
  }
  function poll(nextFight, nextPaused, nextEnglish, powerhouse = false) {
    nextFight = !!nextFight; nextPaused = !!nextPaused; nextEnglish = !!nextEnglish;
    const nextVisible = nextFight && eligible();
    if (fight !== nextFight || paused !== nextPaused || visible !== nextVisible) clear();
    if (draft && (!nextVisible || !nextPaused)) finishLayout(false);
    fight = nextFight; paused = nextPaused; english = nextEnglish; visible = nextVisible;
    window.creatorFighterFullscreen?.refresh(english, eligible(), fight);
    const editing = draft !== null;
    const nextPresentation = `${english}:${!!powerhouse}:${paused}:${visible}:${shape}:${editing}`;
    if (presentation !== nextPresentation) {
      presentation = nextPresentation;
      const wasEditing = !editor.hidden;
      const layoutHasFocus = document.activeElement === layoutButton || (wasEditing && root.contains(document.activeElement));
      root.hidden = !visible; actions.hidden = paused && !editing; dpad.hidden = actions.hidden; orientation.hidden = paused;
      root.setAttribute("data-editing", String(editing)); pause.hidden = editing;
      layoutButton.hidden = !paused || editing; editor.hidden = !editing;
      layoutButton.textContent = english ? "Touch layout" : "Touchindeling";
      editorText.textContent = english ? "Drag movement or attacks to fit your grip." : "Sleep beweging of aanvallen naar je duimen.";
      resetLayout.textContent = english ? "Reset" : "Herstel";
      saveLayout.textContent = english ? "Done" : "Klaar";
      handles.forEach((handle, i) => {
        handle.hidden = !editing;
        handle.setAttribute("aria-label", i === 0 ? (english ? "Move joystick or D-pad" : "Verplaats stick of D-pad")
          : (english ? "Move attack buttons" : "Verplaats aanvalsknoppen"));
      });
      if (editing && !wasEditing) handles[0].focus({ preventScroll: true });
      if (!editing && wasEditing && visible && paused) layoutButton.focus({ preventScroll: true });
      if (layoutHasFocus && visible && !paused) document.getElementById("glcanvas")?.focus({ preventScroll: true });
      for (const [bit, element] of elements) if (bit !== PAUSE) element.disabled = editing;
      const movementLabel = shape === 0 ? (english ? "Drag up to jump" : "Sleep omhoog om te springen")
        : (english ? "D-pad: move and jump" : "D-pad: bewegen en springen");
      dpad.setAttribute("data-shape", String(shape));
      dpad.setAttribute("aria-label", movementLabel); dpad.setAttribute("title", movementLabel);
      orientation.textContent = english ? "Try landscape" : "Probeer liggend";
      for (const [name, bit, en, nl] of buttons) {
        const variants = powerhouse ? {32:["Dumbbell","Halter"],64:["Dumbbell toss","Halterworp"],2048:["Headbutt","Kopstoot"]}
          : {32:["Club","Knuppel"],64:["Solar beam","Zonnestraal"],2048:["Solar club","Zonneknuppel"]};
        const label = variants[bit]?.[english ? 0 : 1] || (english ? en : nl);
        const button = elements.get(bit), text = actionLabels[name];
        if (button.textContent !== text) button.textContent = text;
        button.setAttribute("aria-label", label); button.setAttribute("title", label);
      }
      const pauseLabel = paused ? (english ? "Resume" : "Verder") : (english ? "Pause" : "Pauze");
      pause.setAttribute("aria-label", pauseLabel); pause.setAttribute("title", pauseLabel);
      const pauseIcon = `<svg viewBox="0 0 12 12" shape-rendering="crispEdges" aria-hidden="true"><path fill="#fff6dc" d="${paused ? "M3 1L11 6 3 11Z" : "M2 1H5V11H2ZM7 1H10V11H7Z"}"/></svg>`;
      if (pause.innerHTML !== pauseIcon) pause.innerHTML = pauseIcon;
    }
    showHint();
    const heldGuard = [...pointers.values()].includes(GUARD) ? GUARD : 0;
    const mask = visible ? pending | (paused ? 0 : (direction & ~UP) | heldGuard) | (activity ? ACTIVITY : 0) : 0;
    pending = 0; activity = false;
    window.creatorFighterTouch = { mode, shape, visible, paused, pointers: pointers.size, mask };
    return mask;
  }
  build();
  function hideOnFocusLoss() {
    clear();
    if (draft) finishLayout(false);
    root.hidden = true; presentation = "";
  }
  window.addEventListener("blur", () => { unfocused = true; hideOnFocusLoss(); });
  window.addEventListener("focus", () => { unfocused = false; });
  window.addEventListener("pagehide", hideOnFocusLoss);
  document.addEventListener("visibilitychange", () => { if (document.hidden) hideOnFocusLoss(); });
  window.addEventListener("resize", clear);
  document.addEventListener("fullscreenchange", clear);
  miniquad_add_plugin({ name: "creator_fighter_touch", version: 1, register_plugin(imports) {
    imports.env.cf_touch_poll = poll;
    imports.env.cf_touch_available = () => eligible() ? 1 : 0;
    imports.env.cf_touch_mode = () => mode;
    imports.env.cf_touch_shape = () => shape;
    imports.env.cf_touch_set_shape = value => {
      shape = [0, 1].includes(value) ? value : 0; clear(); presentation = "";
      try { localStorage.setItem("creator-fighter-core-touch-shape", String(shape)); } catch {}
    };
    imports.env.cf_touch_set_mode = value => {
      mode = [0, 1, 2].includes(value) ? value : 0; clear();
      try { localStorage.setItem("creator-fighter-core-touch", String(mode)); } catch {}
    };
  } });
})();
