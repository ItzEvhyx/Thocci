import { api } from "./bridge.js";

export function mountFloatingSettings(dialog, trigger, { getPrefs, onLayout }) {
  dialog.innerHTML = `
    <header class="modal-header">
      <h2 id="floatingSettingsHeading" class="modal-title">Floating keyboard</h2>
      <button type="button" class="modal-close" aria-label="Close keyboard settings" data-close>×</button>
    </header>
    <div class="modal-body floating-options-body">
      <div class="floating-size-label"><label for="floatingSize">Keyboard size</label><output id="floatingSizeValue" for="floatingSize">100%</output></div>
      <input id="floatingSize" type="range" min="50" max="200" step="5" value="100" aria-describedby="floatingSizeHint">
      <div id="floatingSizeHint" class="floating-range-hints"><span>Small</span><button type="button" class="floating-customize-btn" id="floatingResetSize">Reset size</button><span>Large</span></div>
      <div class="floating-follow-row">
        <span><span id="floatingFollowLabel">Follow cursor</span><small>Turn off to keep the keyboard in one place.</small></span>
        <button id="floatingFollowToggle" type="button" class="switch-btn" role="switch" aria-checked="true" aria-labelledby="floatingFollowLabel"><span class="switch-knob" aria-hidden="true"></span></button>
      </div>
      <p id="floatingPositionHint" class="floating-options-hint"></p>
      <p id="floatingSettingsError" class="floating-settings-error" role="alert" hidden></p>
    </div>
    <footer class="modal-footer modal-footer--end">
      <button id="floatingMoveBtn" type="button" class="btn-secondary">Move keyboard</button>
      <button type="button" class="btn-primary" data-close autofocus>Done</button>
    </footer>`;
  const size = dialog.querySelector("#floatingSize");
  const value = dialog.querySelector("#floatingSizeValue");
  const follow = dialog.querySelector("#floatingFollowToggle");
  const move = dialog.querySelector("#floatingMoveBtn");
  const hint = dialog.querySelector("#floatingPositionHint");
  const error = dialog.querySelector("#floatingSettingsError");
  let following = true;
  let dirty = false;
  let edit = 0;
  let frame = null;
  let writes = Promise.resolve();
  let destroyed = false;

  function showError(err) { if (!destroyed) { error.hidden = false; error.textContent = String(err); } }
  function updateLabels() {
    value.textContent = `${size.value}%`;
    follow.setAttribute("aria-checked", String(following));
    move.disabled = !getPrefs().floating_keyboard;
    hint.textContent = !getPrefs().floating_keyboard ? "Enable Floating keyboard to move it on your desktop."
      : "Choose Move keyboard, drag it into place, then select Done on the keyboard. This turns off cursor following.";
  }
  function write(persist) {
    const percent = Number(size.value);
    const cursor = following;
    const version = edit;
    const request = writes.then(() => api.configureFloatingKeyboard(percent, cursor, persist));
    writes = request.catch(() => {});
    return request.then((state) => {
      if (persist && !destroyed) {
        onLayout(state.layout);
        if (edit === version) dirty = false;
      }
      return state;
    });
  }
  function save() {
    if (frame !== null) { cancelAnimationFrame(frame); frame = null; }
    return dirty ? write(true) : writes;
  }
  async function open() {
    if (destroyed || dialog.open) return;
    trigger.disabled = true;
    try {
      await writes;
      const state = await api.floatingKeyboardLayout();
      if (destroyed) return;
      const layout = state?.layout || getPrefs().floating_keyboard_layout || {};
      size.value = layout.size_percent || 100;
      following = layout.follow_cursor !== false;
      dirty = false;
      error.hidden = true;
      updateLabels();
      dialog.returnValue = "";
      dialog.showModal();
    } catch (err) { showError(err); }
    finally { trigger.disabled = false; }
  }
  trigger.addEventListener("click", open);
  size.addEventListener("input", () => {
    dirty = true; edit += 1; updateLabels();
    if (frame === null) frame = requestAnimationFrame(() => {
      frame = null;
      // Live resizing is runtime-only. Persist once when the slider is released.
      void write(false).catch(showError);
    });
  });
  size.addEventListener("change", () => { void save().catch(showError); });
  follow.addEventListener("click", async () => {
    following = !following; dirty = true; edit += 1;
    updateLabels(); follow.disabled = true;
    try { await save(); } catch (err) { showError(err); }
    finally { follow.disabled = false; }
  });
  dialog.querySelector("#floatingResetSize").addEventListener("click", () => {
    size.value = "100"; dirty = true; edit += 1; updateLabels();
    void save().catch(showError);
  });
  move.addEventListener("click", async () => {
    move.disabled = true;
    try {
      await save();
      const state = await api.positionFloatingKeyboard(true);
      onLayout(state.layout);
      dialog.close("position");
    } catch (err) { showError(err); }
    finally { move.disabled = !getPrefs().floating_keyboard; }
  });
  for (const button of dialog.querySelectorAll("[data-close]")) button.addEventListener("click", () => dialog.close());
  dialog.addEventListener("close", () => {
    if (!destroyed && dialog.returnValue !== "position") void save().catch(showError);
    trigger.focus({ preventScroll: true });
  });
  return {
    destroy() {
      if (frame !== null) cancelAnimationFrame(frame);
      destroyed = true;
      trigger.removeEventListener("click", open);
      dialog.close();
    },
  };
}
