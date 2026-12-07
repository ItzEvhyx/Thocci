import { api, listenEvent } from "./bridge.js";
import { mountInteractiveKeyboard } from "./keyboard.js";

export async function mountFloatingKeyboard(root) {
  document.body.className = "mode-floating-keyboard";
  const appearance = window.matchMedia("(prefers-color-scheme: dark)");
  const followSystem = () => { document.documentElement.dataset.theme = appearance.matches ? "dark" : "light"; };
  followSystem();
  appearance.addEventListener("change", followSystem);
  const toolbar = document.createElement("div");
  toolbar.className = "floating-position-toolbar";
  toolbar.hidden = true;
  toolbar.setAttribute("role", "toolbar");
  toolbar.setAttribute("aria-label", "Position keyboard");
  toolbar.innerHTML = `<span class="floating-position-handle">Drag keyboard</span><button type="button" aria-label="Done positioning keyboard">Done</button>`;
  const handle = toolbar.querySelector(".floating-position-handle");
  const done = toolbar.querySelector("button");
  const container = document.createElement("div");
  container.className = "floating-keyboard-card";
  container.setAttribute("aria-hidden", "true");
  root.replaceChildren(toolbar, container);
  const keyboard = await mountInteractiveKeyboard(container, { interactive: false, bindLocal: false });
  let positioning = false;
  let layoutRevision = -1;
  let gesture = null;
  let dragWrites = Promise.resolve();
  function showError(err) { handle.textContent = String(err); }
  function enqueueDrag(phase, xRatio = 0, yRatio = 0) {
    const request = dragWrites.then(() => api.dragFloatingKeyboard(phase, xRatio, yRatio));
    dragWrites = request.catch(showError);
    return request;
  }
  function applyLayout(state) {
    if (!state || (Number.isFinite(state.revision) && state.revision < layoutRevision)) return;
    layoutRevision = state.revision ?? layoutRevision;
    positioning = Boolean(state.positioning);
    document.body.classList.toggle("is-positioning", positioning);
    toolbar.hidden = !positioning;
    if (!positioning) {
      if (gesture) {
        const current = gesture;
        gesture = null;
        try { current.target.releasePointerCapture(current.pointer); } catch {}
      }
      document.body.classList.remove("is-dragging");
    }
  }
  function startDrag(ev) {
    if (!positioning || ev.button !== 0 || gesture) return;
    ev.preventDefault();
    gesture = { pointer: ev.pointerId, target: ev.currentTarget };
    ev.currentTarget.setPointerCapture(ev.pointerId);
    document.body.classList.add("is-dragging");
    handle.textContent = "Drag keyboard";
    // Send only the grab point within the window. Native AppKit cursor tracking
    // owns movement; browser screen-coordinate direction and DPI cannot invert it.
    void enqueueDrag("begin", ev.clientX / window.innerWidth, ev.clientY / window.innerHeight).catch(() => {});
  }
  function endDrag(ev) {
    if (!gesture || gesture.pointer !== ev.pointerId) return;

    const current = gesture;
    gesture = null;
    document.body.classList.remove("is-dragging");
    try { current.target.releasePointerCapture(ev.pointerId); } catch {}
    void enqueueDrag("end").catch(() => {});
  }
  function cancelDrag(ev) {
    if (!gesture || gesture.pointer !== ev.pointerId) return;
    gesture = null;
    document.body.classList.remove("is-dragging");
    void enqueueDrag("end").catch(() => {});
  }
  for (const target of [handle, container]) {
    target.addEventListener("pointerdown", startDrag);
    target.addEventListener("pointerup", endDrag);
    target.addEventListener("pointercancel", cancelDrag);
    target.addEventListener("lostpointercapture", cancelDrag);
  }
  done.addEventListener("click", async () => {
    done.disabled = true;
    try { await dragWrites; applyLayout(await api.positionFloatingKeyboard(false)); }
    catch (err) { showError(err); }
    finally { done.disabled = false; }
  });
  const stopKeys = await listenEvent("thocci://visual-keys", (state) => keyboard.setPhysicalSnapshot(state));
  const stopVisibility = await listenEvent("thocci://floating-visible", (visible) => {
    container.classList.toggle("is-visible", Boolean(visible));
  });
  const stopLayout = await listenEvent("thocci://floating-layout", applyLayout);
  applyLayout(await api.floatingKeyboardLayout());
  keyboard.setPhysicalSnapshot(await api.floatingKeyboardSnapshot());
  // Native opacity remains zero until styles, renderer and event subscriptions are ready.
  await api.floatingKeyboardReady();
  requestAnimationFrame(() => container.classList.add("is-visible"));
  window.addEventListener("pagehide", () => {
    stopKeys(); stopVisibility(); stopLayout(); keyboard.destroy(); appearance.removeEventListener("change", followSystem);
  }, { once: true });
}
