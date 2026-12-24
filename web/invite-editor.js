"use strict";
(() => {
  const canvas = document.getElementById("glcanvas");
  const target = document.getElementById("invite-target");
  const edit = document.getElementById("invite-edit");
  const cardPaste = document.getElementById("invite-card-paste");
  const dialog = document.getElementById("invite-editor");
  const form = dialog.querySelector("form");
  const label = document.getElementById("invite-label");
  const input = document.getElementById("invite-value");
  const paste = document.getElementById("invite-paste");
  const join = document.getElementById("invite-join");
  const cancel = document.getElementById("invite-cancel");
  const feedback = document.getElementById("invite-feedback");
  const decoder = new TextDecoder(), encoder = new TextEncoder();
  const labels = {
    en: {
      label: "Room code or invite link", paste: "Paste", join: "Join", cancel: "Cancel",
      invalid: "Enter a 24-character room code or an invite link.",
      denied: "Touch and hold the field to paste, or type the room code.",
    },
    nl: {
      label: "Kamercode of uitnodigingslink", paste: "Plakken", join: "Deelnemen", cancel: "Annuleren",
      invalid: "Voer een kamercode van 24 tekens of een uitnodigingslink in.",
      denied: "Houd het veld ingedrukt om te plakken, of typ de kamercode.",
    },
  };
  let language, copy, bounds, geometry, starter = "", submission = "", generation = 0;
  const coarse = matchMedia("(pointer: coarse)");

  function localize(nextLanguage) {
    if (language === nextLanguage) return;
    language = nextLanguage;
    copy = labels[language];
    label.textContent = copy.label;
    edit.setAttribute("aria-label", copy.label);
    cardPaste.setAttribute("aria-label", copy.paste);
    paste.textContent = copy.paste;
    join.textContent = copy.join;
    cancel.textContent = copy.cancel;
  }

  function resizeEditor() {
    const viewport = window.visualViewport;
    dialog.style.setProperty("--invite-height", `${viewport?.height ?? innerHeight}px`);
    dialog.style.setProperty("--invite-top", `${viewport?.offsetTop ?? 0}px`);
  }

  function showFeedback(message, invalid = false) {
    feedback.textContent = message;
    input.setAttribute("aria-invalid", String(invalid));
  }

  function closeEditor() {
    if (!dialog.open) return;
    generation++;
    submission = "";
    dialog.close();
    canvas.focus({ preventScroll: true });
  }

  async function pasteInvite() {
    const revision = generation, before = input.value;
    try {
      const value = await navigator.clipboard?.readText?.();
      if (revision !== generation || input.value !== before) return;
      if (!value?.trim()) throw new Error("No clipboard text");
      input.value = value.slice(0, input.maxLength);
      showFeedback("");
    } catch {
      if (revision === generation && input.value === before) showFeedback(copy.denied);
    }
  }

  function openEditor(fromClipboard) {
    if (dialog.open) return;
    generation++;
    input.value = starter;
    showFeedback("");
    resizeEditor();
    dialog.showModal();
    input.focus({ preventScroll: true });
    if (fromClipboard) void pasteInvite();
  }

  edit.addEventListener("click", () => openEditor(false));
  cardPaste.addEventListener("click", () => openEditor(true));
  paste.addEventListener("click", () => {
    input.focus({ preventScroll: true });
    void pasteInvite();
  });
  cancel.addEventListener("click", closeEditor);
  dialog.addEventListener("cancel", event => { event.preventDefault(); closeEditor(); });
  // Miniquad captures clipboard events on window for the canvas.
  for (const type of ["keydown", "keypress", "keyup", "copy", "cut", "paste"]) {
    dialog.addEventListener(type, event => event.stopPropagation());
  }
  input.addEventListener("input", () => showFeedback(""));
  form.addEventListener("submit", event => {
    event.preventDefault();
    submission = input.value.trim();
    if (!submission) showFeedback(copy.invalid, true);
  });
  window.visualViewport?.addEventListener("resize", resizeEditor);
  window.visualViewport?.addEventListener("scroll", resizeEditor);
  window.addEventListener("resize", () => { geometry = ""; });
  document.addEventListener("fullscreenchange", () => { geometry = ""; });

  window.creatorFighterInvite = {
    frame(online) {
      const visible = online && !!bounds;
      if (target.hidden !== !visible) target.hidden = !visible;
      if (!visible) closeEditor();
      const video = window.creatorFighterVideo;
      if (visible && video) {
        const [x, y, w, h] = bounds;
        const { scale, offsetX, offsetY } = video;
        const key = `${x}:${y}:${w}:${h}:${scale}:${offsetX}:${offsetY}`;
        if (key !== geometry) {
          geometry = key;
          const canvasBounds = canvas.getBoundingClientRect();
          target.style.left = `${canvasBounds.left + offsetX + x * scale}px`;
          target.style.top = `${canvasBounds.top + offsetY + y * scale}px`;
          target.style.width = `${w * scale}px`;
          target.style.height = `${h * scale}px`;
        }
      }
      bounds = null;
    },
  };

  miniquad_add_plugin({ name: "creator_fighter_invite_editor", version: 1, register_plugin(imports) {
    imports.env.cf_net_editor_target = (x, y, w, h, pointer, length, english) => {
      if (!coarse.matches || !navigator.maxTouchPoints || typeof dialog.showModal !== "function") return 0;
      localize(english ? "en" : "nl");
      bounds = [x, y, w, h];
      starter = length ? decoder.decode(new Uint8Array(wasm_memory.buffer, pointer, length)) : "";
      return 1;
    };
    imports.env.cf_net_editor_submit = (pointer, capacity) => {
      if (!submission || !dialog.open) return 0;
      const value = encoder.encode(submission);
      submission = "";
      if (value.length > capacity) {
        showFeedback(copy.invalid, true);
        return 0;
      }
      new Uint8Array(wasm_memory.buffer, pointer, value.length).set(value);
      return value.length;
    };
    imports.env.cf_net_editor_feedback = valid => {
      if (valid) closeEditor();
      else if (dialog.open) showFeedback(copy.invalid, true);
    };
  } });
})();
