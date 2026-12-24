"use strict";
(() => {
  const button = document.createElement("button");
  button.id = "cf-fullscreen"; button.type = "button";
  document.body.appendChild(button);
  const style = document.createElement("style");
  style.textContent = `
#cf-fullscreen {position:fixed;top:max(10px,env(safe-area-inset-top));right:max(12px,env(safe-area-inset-right));z-index:10;width:48px;height:48px;padding:10px;box-sizing:border-box;border:2px solid #dfbb6b;border-radius:50%;background:#14253499;color:#fff0be;touch-action:manipulation;box-shadow:1px 2px #0006}
#cf-fullscreen[hidden] {display:none!important}
#cf-fullscreen[data-fight="true"] {right:calc(max(12px,env(safe-area-inset-right)) + 60px)}
#cf-fullscreen svg {width:24px;height:24px;pointer-events:none}
#cf-fullscreen:disabled {opacity:.5}
`;
  document.head.appendChild(style);
  let english = true, touch = false, fight = false, busy = false, failed = false, presentation = "";
  const active = () => !!document.fullscreenElement;
  const mobile = () => navigator.maxTouchPoints > 0 && !!window.matchMedia?.("(pointer: coarse)").matches;
  const supported = () => typeof document.documentElement.requestFullscreen === "function" && document.fullscreenEnabled !== false;
  function refresh(nextEnglish = english, nextTouch = touch, nextFight = fight) {
    english = !!nextEnglish; touch = !!nextTouch; fight = !!nextFight;
    const visible = touch || mobile(), full = active(), available = supported();
    const key = `${english}:${visible}:${fight}:${full}:${available}:${busy}:${failed}`;
    if (key === presentation) return;
    presentation = key;
    button.hidden = !visible; button.disabled = !available || busy;
    button.setAttribute("data-fight", String(fight));
    button.setAttribute("aria-pressed", String(full));
    const label = !available || failed ? (english ? "Full screen unavailable" : "Volledig scherm niet beschikbaar")
      : full ? (english ? "Exit full screen" : "Volledig scherm sluiten")
      : (english ? "Full screen" : "Volledig scherm");
    button.setAttribute("aria-label", label); button.setAttribute("title", label);
    const path = full ? "M1 4H4V1H6V6H1ZM11 8H8V11H6V6H11Z"
      : "M1 5V1H5V3H3V5ZM11 7V11H7V9H9V7Z";
    button.innerHTML = `<svg viewBox="0 0 12 12" shape-rendering="crispEdges" aria-hidden="true"><path fill="currentColor" d="${path}"/></svg>`;
  }
  function set(enabled) {
    if (busy || active() === enabled) return Promise.resolve(false);
    failed = false; busy = true; refresh();
    let request;
    try {
      // The fullscreen element must contain the canvas and its HTML controls.
      request = enabled ? document.documentElement.requestFullscreen({ navigationUI: "hide" }) : document.exitFullscreen();
    } catch {
      failed = true; busy = false; refresh(); return Promise.resolve(false);
    }
    return Promise.resolve(request).then(() => {
      document.getElementById("glcanvas")?.focus({ preventScroll: true });
      return true;
    }, () => { failed = true; return false; }).finally(() => { busy = false; refresh(); });
  }
  button.addEventListener("pointerdown", event => event.stopPropagation());
  button.addEventListener("click", event => {
    event.preventDefault(); event.stopPropagation(); set(!active());
  });
  document.addEventListener("fullscreenchange", () => { failed = false; refresh(); });
  window.creatorFighterFullscreen = { set, refresh, active };
  refresh();
  miniquad_add_plugin({ name: "creator_fighter_fullscreen", version: 1, register_plugin(imports) {
    imports.env.sapp_set_fullscreen = enabled => { set(!!enabled); };
    imports.env.sapp_is_fullscreen = () => active() ? 1 : 0;
  } });
})();
