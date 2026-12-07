/**
 * Thocci Desktop UI entry point.
 *
 * Routes `?view=quick-actions` to the compact tray popover and the main window
 * to either First-Launch Onboarding or the full Desktop Dashboard.
 */

import { api } from "./bridge.js";
import { mountDashboard } from "./dashboard.js";
import { preloadUiIcons } from "./icons.js";
import { mountOnboarding } from "./onboarding.js";
import { mountQuickActions } from "./quick-actions.js";

async function boot() {
  const root = document.getElementById("app");
  if (!root) return;

  const params = new URLSearchParams(window.location.search);
  const view = params.get("view");

  if (view === "floating-keyboard") {
    const { mountFloatingKeyboard } = await import("./floating-keyboard.js");
    await mountFloatingKeyboard(root);
    return;
  }

  // Single batched IPC call for prefs, daemon status, catalog, and overlay placement
  // (SVG icons/mascot layers are pre-inlined at build time, so preloadUiIcons is instant).
  const [, bootstrap] = await Promise.all([
    preloadUiIcons(),
    api.getBootstrapState(view).catch(() => null),
  ]);

  if (view === "quick-actions") {
    await mountQuickActions(root, { bootstrap });
    return;
  }

  const prefs = bootstrap?.prefs ?? (await api.getUiPrefs());
  if (
    view === "onboarding" ||
    (!prefs.onboarding_completed && view !== "dashboard" && view !== "soundpacks")
  ) {
    await mountOnboarding(root, {
      async onComplete(updatedPrefs) {
        await mountDashboard(root, { initialPrefs: updatedPrefs });
      },
    });
    return;
  }

  await mountDashboard(root, {
    initialPrefs: prefs,
    initialRoute: view === "floating-setup" ? "floating-keyboard" : view === "soundpacks" ? "soundpacks" : null,
    bootstrap,
  });
}

boot().catch((err) => {
  const root = document.getElementById("app");
  if (root) {
    root.innerHTML = `<div style="padding:24px;font-family:sans-serif;color:#b91c1c">Failed to initialize Thocci UI: ${String(err)}</div>`;
  }
  console.error(err);
});
