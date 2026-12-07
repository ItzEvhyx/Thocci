/**
 * Desktop Dashboard (Light & Charcoal Dark themes).
 *
 * - Two-column layout: 246 px clipped sliding sidebar + stationary main workspace.
 * - Playback (Enable Thocci, coalesced Volume 0-100), Soundpacks (Browse, Import WAV),
 *   App (Animate Thocci, Setup guide).
 * - Soundpacks sidebar slides left in 320 ms cubic-bezier(0.55, 0.03, 0.86, 0.50)
 *   and reverses in 260 ms ease-out (0 ms under reduced motion).
 * - Preserves active pack, volume, sidebar view, and search query across theme toggles.
 */

import { api, currentTauriWindow, isTauriRuntime, listenEvent } from "./bridge.js";
import { iconMarkup } from "./icons.js";
import { mountInteractiveKeyboard } from "./keyboard.js";
import { mountFloatingSettings } from "./floating-settings.js";
import {
  MAX_PINNED_PACKS,
  PIN_LIMIT_MESSAGE,
  renderPackCard,
  replaceCards,
  resolvePinnedPacks,
} from "./pack-cards.js";
import { mountSidebarTrinket } from "./sidebar-trinket.js";
import { mountMascotStage } from "./stage.js";
import { mountTypingGame } from "./typing-game.js";

export const APP_RELEASE_NOTES = {
  version: "1.1.7",
  previousVersion: "1.1.6",
  added: [
    "Windows Control Panel (Programs and Features) and Installed apps registration for every Windows installation method, including PowerShell script and portable installs, plus NSIS uninstaller hooks that cleanly stop the background sound engine and purge local state when deleting app data.",
    "One-click Uninstall Thocci flow inside Setup guide (with confirmation modal and optional option to keep settings/soundpacks) on Windows, macOS, and user-space Linux installs — no terminal required.",
    "Platform-specific Uninstalling Thocci guides in Setup guide and README covering Windows Control Panel / Installed apps and macOS Finder -> Applications -> Trash & System Settings -> Storage -> Applications.",
  ],
  changed: [
    "thocci uninstall CLI now cleans up desktop binaries, shortcuts, app launcher entries, caches, and Windows Control Panel registration alongside state files.",
    "Optimized Linux background tray memory/idle CPU usage and fixed Wayland layer-shell overlay sizing, click-through, and closing.",
  ],
  removed: [],
};

export const DEVELOPER_CREDITS = {
  handle: "ItzEvhyx",
  name: "Yhvhan Suba",
  email: "Subayhvhan@gmail.com",
  githubUrl: "https://github.com/ItzEvhyx",
};

export function renderSetupGuideReleaseSection(appVersion, releaseNotes = APP_RELEASE_NOTES) {
  const currentVersion = String(appVersion || releaseNotes.version || "1.1.7").replace(/^v/i, "");
  const prevVersion = String(releaseNotes.previousVersion || "").replace(/^v/i, "");
  const groups = [
    { key: "added", label: "Added", items: releaseNotes.added || [] },
    { key: "changed", label: "Changed", items: releaseNotes.changed || [] },
    { key: "removed", label: "Removed", items: releaseNotes.removed || [] },
  ].filter((group) => group.items.length > 0);

  return `
    <section class="guide-section guide-version-section" aria-label="App version and release notes">
      <div class="guide-version-header">
        <div class="guide-version-title-group">
          <h3>Version</h3>
          <span class="guide-version-pill">v${escapeHtml(currentVersion)}</span>
        </div>
        ${prevVersion ? `<span class="guide-version-compare">Changes from v${escapeHtml(prevVersion)}</span>` : ""}
      </div>
      <div class="guide-changelog">
        ${groups
          .map(
            (group) => `
              <div class="guide-changelog-group">
                <span class="guide-change-tag guide-change-tag--${group.key}">${group.label}</span>
                <ul class="guide-changelog-list">
                  ${group.items.map((item) => `<li>${escapeHtml(item)}</li>`).join("")}
                </ul>
              </div>
            `,
          )
          .join("")}
      </div>
    </section>
  `;
}

export function renderSetupGuideMacosTroubleshootingSection(os, daemonExe = "") {
  if (String(os || "").toLowerCase() !== "macos") {
    return "";
  }
  const captureNote = daemonExe
    ? ` (or press <strong>Cmd+Shift+G</strong> to pick <code class="guide-code">${escapeHtml(daemonExe)}</code> if using the CLI)`
    : "";
  return `
    <section class="guide-section guide-macos-troubleshooting" aria-label="macOS troubleshooting">
      <h3>4. macOS troubleshooting</h3>
      <p class="guide-troubleshooting-label"><strong>Blocked as an “unverified developer” (no Terminal required):</strong></p>
      <ol>
        <li>If your browser warns about the <code class="guide-code">.dmg</code> download, choose <strong>Keep</strong> or <strong>Allow</strong>, then open the disk image and drag <strong>Thocci</strong> into <strong>Applications</strong>.</li>
        <li>Try opening <strong>Thocci</strong> from <strong>Applications</strong> once. When macOS blocks it, click <strong>Done</strong> or <strong>OK</strong> (do not click <em>Move to Trash</em>).</li>
        <li>Open <strong>System Settings → Privacy &amp; Security</strong>, scroll down to <strong>Security</strong>, click <strong>Open Anyway</strong> next to the Thocci message, authenticate, and click <strong>Open</strong>.</li>
        <li>On macOS 14 Sonoma and earlier, you can also right-click <strong>Thocci</strong> in <strong>Applications</strong> → <strong>Open</strong> → <strong>Open</strong>. If macOS instead says Thocci is “damaged and can’t be opened,” run <code class="guide-code">xattr -cr /Applications/Thocci.app</code> in Terminal and reopen it.</li>
      </ol>
      <p class="guide-troubleshooting-label" style="margin-top:10px"><strong>Accidentally closed the Input Monitoring popup (no sound in other apps):</strong></p>
      <ol>
        <li>Open <strong>System Settings → Privacy &amp; Security → Input Monitoring</strong>.</li>
        <li>If <strong>Thocci</strong> is already listed, turn its switch <strong>On</strong>.</li>
        <li>If <strong>Thocci</strong> isn’t listed, click <strong>+</strong> at the bottom of the list, authenticate with Touch ID or your password, choose <strong>Applications → Thocci.app</strong>${captureNote}, and click <strong>Open</strong>.</li>
        <li>If an older <strong>Thocci</strong> entry is already on after an update but still silent, select it, click <strong>−</strong> to remove it, then add <strong>Thocci.app</strong> back with <strong>+</strong>.</li>
        <li>Click <strong>Quit Thocci</strong> below (or press <strong>Cmd+Q</strong>), reopen Thocci, and turn on <strong>Enable Thocci</strong>.</li>
      </ol>
    </section>
  `;
}

export function renderSetupGuideUninstallSection(info) {
  const os = String(info?.os || "").toLowerCase();
  const uninstall = info?.uninstall;
  const fallbackSteps =
    os === "windows"
      ? [
          "Open Windows Settings -> Apps -> Installed apps (or Control Panel -> Programs and Features).",
          "Select Thocci and click Uninstall — no terminal required.",
        ]
      : os === "macos"
        ? [
            "Quit Thocci first (Cmd+Q or menu bar icon -> Quit Thocci).",
            "Open Finder -> Applications and drag Thocci to the Trash (or delete it from System Settings -> General -> Storage -> Applications).",
          ]
        : [
            "Run `thocci uninstall` in your terminal, or remove Thocci from your Software Center (`sudo apt remove thocci` for .deb installs).",
          ];

  const steps =
    Array.isArray(uninstall?.manual_steps) && uninstall.manual_steps.length > 0
      ? uninstall.manual_steps
      : fallbackSteps;
  const supported = Boolean(uninstall?.supported);
  const note = !supported && uninstall?.summary ? uninstall.summary : "";

  return `
    <section class="guide-section guide-uninstall-section" aria-label="Uninstalling Thocci">
      <h3>Uninstalling Thocci</h3>
      <ul>
        ${steps.map((step) => `<li>${escapeHtml(step)}</li>`).join("")}
      </ul>
      ${
        supported
          ? `<div class="guide-uninstall-actions">
               <button id="guideUninstallBtn" type="button" class="btn-danger-ghost">Uninstall Thocci…</button>
             </div>`
          : note
            ? `<p class="guide-uninstall-note">${escapeHtml(note)}</p>`
            : ""
      }
    </section>
  `;
}

export function renderSetupGuideCreditsSection(credits = DEVELOPER_CREDITS) {
  return `
    <section class="guide-section guide-credits-section" aria-label="Developer credits">
      <h3>Credits</h3>
      <p>Created and developed by <strong>${escapeHtml(credits.name)}</strong>.</p>
      <div class="guide-credits-grid">
        <div class="guide-diag-item">
          <span class="guide-diag-label">GitHub</span>
          <a class="guide-diag-value guide-credit-link" href="${escapeHtml(credits.githubUrl)}" target="_blank" rel="noopener noreferrer">${escapeHtml(credits.handle)}</a>
        </div>
        <div class="guide-diag-item">
          <span class="guide-diag-label">Email</span>
          <a class="guide-diag-value guide-credit-link" href="mailto:${escapeHtml(credits.email)}">${escapeHtml(credits.email)}</a>
        </div>
      </div>
    </section>
  `;
}

export function isTextEditableElement(el) {
  if (!el || typeof el.tagName !== "string") return false;
  const tag = el.tagName.toUpperCase();
  if (tag === "TEXTAREA") return true;
  if (el.isContentEditable) return true;
  if (tag === "INPUT") {
    const type = (el.type || el.getAttribute?.("type") || "text").toLowerCase();
    return !["range", "button", "submit", "reset", "checkbox", "radio"].includes(type);
  }
  return false;
}

export function isPointerBlurControl(el) {
  if (!el || typeof el.tagName !== "string") return false;
  const tag = el.tagName.toUpperCase();
  if (tag === "BUTTON") return true;
  if (tag === "INPUT") {
    const type = (el.type || el.getAttribute?.("type") || "text").toLowerCase();
    return ["range", "button", "submit", "reset", "checkbox", "radio"].includes(type);
  }
  const role = el.getAttribute?.("role");
  return role === "button" || role === "switch";
}

function soundpackSource(pack) {
  return pack.source || (pack.origin === "imported" ? "Imported WAVs" : "Original library");
}

export function groupCatalogBySource(catalog) {
  const sections = new Map();
  for (const pack of catalog) {
    const source = soundpackSource(pack);
    if (!sections.has(source)) sections.set(source, []);
    sections.get(source).push(pack);
  }
  return sections;
}

export function filterCatalog(catalog, query) {
  const q = (query || "").trim().toLowerCase();
  if (!q) return catalog;
  return catalog.filter(
    (pack) =>
      pack.display_name.toLowerCase().includes(q) ||
      pack.id.toLowerCase().includes(q) ||
      soundpackSource(pack).toLowerCase().includes(q) ||
      (pack.subtitle && pack.subtitle.toLowerCase().includes(q)) ||
      (pack.raw_name && pack.raw_name.toLowerCase().includes(q)),
  );
}

export async function mountDashboard(root, { initialPrefs, initialRoute = null, bootstrap = null }) {
  document.body.className = "mode-dashboard";

  const systemDarkQuery = window.matchMedia("(prefers-color-scheme: dark)");
  let prefs = {
    ...initialPrefs,
    pinned_packs: Array.isArray(initialPrefs?.pinned_packs) ? [...initialPrefs.pinned_packs] : [],
  };
  let catalog = [];
  let status = {
    running: false,
    responsive: false,
    pid: null,
    volume: 100,
    pack: "cherry-mx",
    stereo: false,
    saved_volume: 100,
    saved_pack: "cherry-mx",
    saved_stereo: false,
  };
  let platformInfo = null;
  let sidebarView = initialRoute === "soundpacks" ? "soundpacks" : "settings";
  let searchQuery = "";
  let banner = null; // { kind: 'error'|'warn'|'success', text, showGuide? }
  let isTogglingEngine = false;
  let isSwitchingPack = false;
  let isSavingStereo = false;
  let floatingBusy = false;
  let isImporting = false;
  let isDeletingPack = false;
  let volumeDragging = false;
  let catalogDirty = true;

  // Reuse single batched bootstrap IPC when available; defer `getPlatformInfo()`
  // until the Setup guide is actually opened so startup stays minimal.
  let initialPlacement = bootstrap?.overlay_placement ?? null;
  if (bootstrap) {
    if (bootstrap.status) status = bootstrap.status;
    if (Array.isArray(bootstrap.catalog)) catalog = bootstrap.catalog;
  } else {
    const [placement, fetchedStatus, fetchedCatalog] = await Promise.all([
      api.getOverlayPlacement().catch(() => null),
      api.getStatus().catch(() => status),
      api.listPackCatalog().catch(() => []),
    ]);
    initialPlacement = placement;
    if (fetchedStatus) status = fetchedStatus;
    if (Array.isArray(fetchedCatalog)) catalog = fetchedCatalog;
  }

  let layerPanelMode = false;
  let layerRect = { x: 380, y: 137, width: 1160, height: 806, screenWidth: 1920, screenHeight: 1080 };
  if (initialPlacement && initialPlacement.layerShell) {
    layerPanelMode = true;
    document.body.dataset.layerPanel = "true";
    layerRect = {
      x: Math.round(initialPlacement.x),
      y: Math.round(initialPlacement.y),
      width: Math.round(initialPlacement.width),
      height: Math.round(initialPlacement.height),
      screenWidth: Math.round(initialPlacement.screenWidth || window.innerWidth || 1920),
      screenHeight: Math.round(initialPlacement.screenHeight || window.innerHeight || 1080),
    };
  }
  const initialEnabledAttr = status.running ? "true" : "false";

  function resolvedTheme() {
    if (prefs.theme === "light" || prefs.theme === "dark") {
      return prefs.theme;
    }
    return systemDarkQuery.matches ? "dark" : "light";
  }

  let stage = null;
  let lastAppliedTheme = null;

  function applyTheme({ atomic = false } = {}) {
    const theme = resolvedTheme();
    const rootEl = document.documentElement;
    if (atomic) {
      rootEl.classList.add("is-theme-switching");
    }
    if (rootEl.getAttribute("data-theme") !== theme) {
      rootEl.setAttribute("data-theme", theme);
    }
    stage?.setTheme?.(theme);
    const themeBtn = root.querySelector("#themeToggleBtn");
    if (themeBtn && lastAppliedTheme !== theme) {
      if (theme === "dark") {
        themeBtn.innerHTML = `${iconMarkup("light-mode")}<span>Light mode</span>`;
        themeBtn.setAttribute("aria-label", "Switch to light mode");
      } else {
        themeBtn.innerHTML = `${iconMarkup("dark-mode")}<span>Dark mode</span>`;
        themeBtn.setAttribute("aria-label", "Switch to dark mode");
      }
    }
    lastAppliedTheme = theme;
    if (atomic) {
      // Flush style once while transitions are frozen so 150+ elements snap cleanly.
      void rootEl.offsetHeight;
      rootEl.classList.remove("is-theme-switching");
    }
  }

  root.innerHTML = `
    <div class="dashboard-shell is-pre-enter" data-thocci-enabled="${initialEnabledAttr}">
      <div class="resize-handle resize-handle--n" data-resize="North" aria-hidden="true"></div>
      <div class="resize-handle resize-handle--s" data-resize="South" aria-hidden="true"></div>
      <div class="resize-handle resize-handle--w" data-resize="West" aria-hidden="true"></div>
      <div class="resize-handle resize-handle--e" data-resize="East" aria-hidden="true"></div>
      <div class="resize-handle resize-handle--nw" data-resize="NorthWest" aria-hidden="true"></div>
      <div class="resize-handle resize-handle--ne" data-resize="NorthEast" aria-hidden="true"></div>
      <div class="resize-handle resize-handle--sw" data-resize="SouthWest" aria-hidden="true"></div>
      <div class="resize-handle resize-handle--se" data-resize="SouthEast" aria-hidden="true"></div>

      <aside
        id="sidebarContainer"
        class="sidebar-container"
        data-view="${sidebarView}"
        data-transition="none"
        aria-label="Thocci controls"
      >
        <!-- Main Settings Sidebar Pane -->
        <div id="settingsPane" class="sidebar-pane sidebar-pane--settings">
          <header class="sidebar-brand" data-tauri-drag-region>
            <img class="sidebar-wordmark" src="./vendor/brand/thocci-wordmark.svg" width="388" height="99" alt="Thocci" draggable="false" />
          </header>

          <section class="sidebar-group" aria-labelledby="grpPlayback">
            <h2 id="grpPlayback" class="sidebar-group-label">Playback</h2>

            <div id="enableRow" class="sidebar-row sidebar-row--enable-master">
              <div class="sidebar-row-left">
                ${iconMarkup("power")}
                <span class="sidebar-row-title">Enable Thocci</span>
              </div>
              <button
                id="enableToggle"
                type="button"
                class="switch-btn"
                role="switch"
                aria-checked="${initialEnabledAttr}"
                aria-label="Enable Thocci"
              >
                <span class="switch-knob" aria-hidden="true"></span>
              </button>
            </div>

            <div class="sidebar-row sidebar-row--stack sidebar-row--volume">
              <div class="sidebar-row-top">
                <label for="volumeSlider" class="sidebar-row-title">Volume</label>
                <span id="volumeValue" class="sidebar-row-value">100%</span>
              </div>
              <div id="volumeControl" class="vol-control" style="--vol-ratio: 1; --vol-pct: 100%;">
                <div class="vol-fill" aria-hidden="true"></div>
                <div class="vol-dots" aria-hidden="true">
                  <span class="vol-dot" data-step="0" data-filled="true"></span>
                  <span class="vol-dot" data-step="20" data-filled="true"></span>
                  <span class="vol-dot" data-step="40" data-filled="true"></span>
                  <span class="vol-dot" data-step="60" data-filled="true"></span>
                  <span class="vol-dot" data-step="80" data-filled="true"></span>
                  <span class="vol-dot" data-step="100" data-filled="true"></span>
                </div>
                <div class="vol-thumb-keycap" aria-hidden="true">
                  ${iconMarkup("volume")}
                </div>
                <input
                  id="volumeSlider"
                  class="volume-slider"
                  type="range"
                  min="0"
                  max="100"
                  step="1"
                  value="100"
                  aria-label="Volume"
                  aria-valuetext="100 percent"
                />
              </div>
            </div>
          </section>

          <section class="sidebar-group" aria-labelledby="grpSoundpacks">
            <h2 id="grpSoundpacks" class="sidebar-group-label">Soundpacks</h2>

            <button
              id="browseSoundpacksBtn"
              type="button"
              class="sidebar-row sidebar-row--button sidebar-row--highlight"
            >
              <div class="sidebar-row-left">
                ${iconMarkup("keyboard")}
                <div class="sidebar-row-text">
                  <span class="sidebar-row-title">Browse soundpacks</span>
                  <span id="activePackSubtitle" class="sidebar-row-sub">Loading…</span>
                </div>
              </div>
              ${iconMarkup("chevron-right", "ui-icon--chevron")}
            </button>

            <button id="importWavBtn" type="button" class="sidebar-row sidebar-row--button">
              <div class="sidebar-row-left">
                ${iconMarkup("import-wav")}
                <span id="importWavLabel" class="sidebar-row-title">Import WAV</span>
              </div>
            </button>
          </section>

          <section class="sidebar-group" aria-labelledby="grpApp">
            <h2 id="grpApp" class="sidebar-group-label">App</h2>

            <div id="animateRow" class="sidebar-row">
              <div class="sidebar-row-left">
                ${iconMarkup("animate")}
                <span class="sidebar-row-title">Animate Thocci</span>
              </div>
              <button
                id="animateToggle"
                type="button"
                class="switch-btn"
                role="switch"
                aria-checked="${prefs.animate_mascot ? "true" : "false"}"
                aria-label="Animate Thocci"
              >
                <span class="switch-knob" aria-hidden="true"></span>
              </button>
            </div>

            <div id="stereoRow" class="sidebar-row">
              <div class="sidebar-row-left">
                ${iconMarkup("volume")}
                <span class="sidebar-row-title">Stereo audio</span>
              </div>
              <button
                id="stereoToggle"
                type="button"
                class="switch-btn"
                role="switch"
                aria-checked="${status.stereo ? "true" : "false"}"
                aria-label="Stereo audio"
              >
                <span class="switch-knob" aria-hidden="true"></span>
              </button>
            </div>

            <div id="floatingRow" class="sidebar-row">
              <div class="sidebar-row-left">
                ${iconMarkup("keyboard")}
                <span class="floating-setting-label"><span class="sidebar-row-title">Floating keyboard</span><span class="floating-setting-subline"><span class="floating-setting-note">Experimental</span><button id="floatingOptionsBtn" type="button" class="floating-customize-btn" aria-label="Customize floating keyboard">Customize…</button></span></span>
              </div>
              <button id="floatingToggle" type="button" class="switch-btn" role="switch"
                aria-checked="${prefs.floating_keyboard ? "true" : "false"}" aria-label="Floating keyboard" aria-describedby="floatingExperimental">
                <span class="switch-knob" aria-hidden="true"></span>
              </button>
              <span id="floatingExperimental" hidden>Experimental, macOS only</span>
            </div>

            <button id="setupGuideBtn" type="button" class="sidebar-row sidebar-row--button">
              <div class="sidebar-row-left">
                ${iconMarkup("setup-guide")}
                <span class="sidebar-row-title">Setup guide</span>
              </div>
            </button>
          </section>

          <div id="sidebarFooter" class="sidebar-footer">
            <div id="sidebarTrinket" class="sidebar-trinket" aria-hidden="true"></div>
          </div>
        </div>

        <!-- Soundpacks Browser Sidebar Pane -->
        <div id="soundpacksPane" class="sidebar-pane sidebar-pane--soundpacks">
          <header class="sp-header">
            <button
              id="spBackBtn"
              type="button"
              class="sp-back-btn"
              aria-label="Back to settings"
            >
              ${iconMarkup("chevron-right", "ui-icon--flip-x")}
            </button>
            <h2 class="sp-title">Soundpacks</h2>
          </header>

          <div class="sp-search-wrap">
            <label for="spSearchInput" class="sr-only">Search soundpacks</label>
            <span class="sp-search-icon" aria-hidden="true">${iconMarkup("search")}</span>
            <input
              id="spSearchInput"
              class="sp-search-input"
              type="search"
              placeholder="Search soundpacks"
              autocomplete="off"
              spellcheck="false"
            />
            <button
              id="spSearchClear"
              type="button"
              class="sp-search-clear"
              aria-label="Clear search"
              hidden
            >
              ×
            </button>
          </div>

          <div id="spListScroll" class="sp-list-scroll" role="region" aria-label="Soundpack catalog"></div>
        </div>
      </aside>

      <main class="workspace">
        <div class="workspace-inner">
          <header id="workspaceHeader" class="workspace-header" data-tauri-drag-region>
            <div class="workspace-heading-group" data-tauri-drag-region>
              <h1 class="workspace-title" data-tauri-drag-region>Home</h1>
              <p class="workspace-subtitle" data-tauri-drag-region>Type or click any key to preview your soundpack.</p>
            </div>
            <div class="workspace-header-right">
              <div class="workspace-header-actions">
                <button id="themeToggleBtn" type="button" class="theme-pill"></button>
                <button id="windowCloseBtn" type="button" class="window-close-btn" aria-label="Close window" title="Close">
                  <svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true">
                    <path d="M2.5 2.5L9.5 9.5M9.5 2.5L2.5 9.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>
                  </svg>
                </button>
              </div>
              <button id="challengeTriggerBtn" type="button" class="challenge-trigger-btn">
                <span>Up for a speed test? Try the 20s challenge</span>
                ${iconMarkup("chevron-right", "challenge-trigger-chevron")}
              </button>
            </div>
          </header>

          <div id="bannerSlot" role="status" aria-live="polite" hidden></div>

          <div class="stage-slot">
            <div id="stageCard" class="stage-card"></div>
            <div id="typingGameCard" class="typing-game-card" hidden></div>
          </div>
          <div id="keyboardCard" class="keyboard-card"></div>
          <div id="typedFlyLayer" class="typed-fly-layer" aria-hidden="true"></div>
        </div>
      </main>
      <dialog id="floatingOptions" class="modal-card floating-disclaimer floating-options" aria-labelledby="floatingSettingsHeading"></dialog>
      <dialog id="floatingDisclaimer" class="modal-card floating-disclaimer" aria-labelledby="floatingDisclaimerHeading">
        <h2 id="floatingDisclaimerHeading" class="modal-title">Experimental Feature</h2>
        <p>The floating keyboard is currently experimental and optimized for macOS. You may encounter unexpected behavior, visual glitches, positioning issues, performance inconsistencies, or compatibility problems.</p>
        <p>Some keystrokes may not be available for visualization due to macOS security and privacy restrictions.</p>
        <p>You can disable this feature at any time from the application settings.</p>
        <form method="dialog" class="modal-footer modal-footer--end">
          <button value="cancel" type="submit" class="btn-secondary" autofocus>Cancel</button>
          <button value="enable" type="submit" class="btn-primary">Enable floating keyboard</button>
        </form>
      </dialog>
      <div id="setupGuideModal" class="modal-backdrop" hidden></div>
      <div id="deletePackModal" class="modal-backdrop" hidden></div>
      <div id="uninstallModal" class="modal-backdrop" hidden></div>
      <div id="fileDialogScrim" class="file-dialog-scrim" aria-hidden="true" hidden></div>
      <div id="pinFeedback" class="pin-feedback" role="status" aria-live="polite" hidden></div>
    </div>
  `;

  applyTheme();

  const dashboardShell = root.querySelector(".dashboard-shell");
  if (layerPanelMode && dashboardShell) {
    dashboardShell.style.left = `${layerRect.x}px`;
    dashboardShell.style.top = `${layerRect.y}px`;
    dashboardShell.style.width = `${layerRect.width}px`;
    dashboardShell.style.height = `${layerRect.height}px`;
    dashboardShell.style.setProperty("--shell-h", `${layerRect.height}px`);
    for (const dragEl of root.querySelectorAll("[data-tauri-drag-region]")) {
      dragEl.removeAttribute("data-tauri-drag-region");
    }
  }
  const sidebarContainer = root.querySelector("#sidebarContainer");
  const settingsPane = root.querySelector("#settingsPane");
  const soundpacksPane = root.querySelector("#soundpacksPane");
  const enableToggle = root.querySelector("#enableToggle");
  const volumeControl = root.querySelector("#volumeControl");
  const volumeDots = Array.from(root.querySelectorAll(".vol-dot"));
  const volumeSlider = root.querySelector("#volumeSlider");
  const volumeValue = root.querySelector("#volumeValue");
  const browseSoundpacksBtn = root.querySelector("#browseSoundpacksBtn");
  const activePackSubtitle = root.querySelector("#activePackSubtitle");
  const importWavBtn = root.querySelector("#importWavBtn");
  const importWavLabel = root.querySelector("#importWavLabel");
  const animateToggle = root.querySelector("#animateToggle");
  const stereoToggle = root.querySelector("#stereoToggle");
  const floatingToggle = root.querySelector("#floatingToggle");
  const floatingDisclaimer = root.querySelector("#floatingDisclaimer");
  const floatingOptions = root.querySelector("#floatingOptions");
  const floatingSettings = mountFloatingSettings(floatingOptions, root.querySelector("#floatingOptionsBtn"), {
    getPrefs: () => prefs,
    onLayout: (layout) => { prefs = { ...prefs, floating_keyboard_layout: layout }; },
  });
  const setupGuideBtn = root.querySelector("#setupGuideBtn");
  const sidebarTrinketEl = root.querySelector("#sidebarTrinket");
  const spBackBtn = root.querySelector("#spBackBtn");
  const spSearchInput = root.querySelector("#spSearchInput");
  const spSearchClear = root.querySelector("#spSearchClear");
  const spListScroll = root.querySelector("#spListScroll");
  const themeToggleBtn = root.querySelector("#themeToggleBtn");
  const windowCloseBtn = root.querySelector("#windowCloseBtn");
  const challengeTriggerBtn = root.querySelector("#challengeTriggerBtn");
  const workspaceHeader = root.querySelector("#workspaceHeader");
  const sidebarBrand = root.querySelector(".sidebar-brand");
  const bannerSlot = root.querySelector("#bannerSlot");
  const stageCard = root.querySelector("#stageCard");
  const typingGameCard = root.querySelector("#typingGameCard");
  const keyboardCard = root.querySelector("#keyboardCard");
  const typedFlyLayer = root.querySelector("#typedFlyLayer");
  const workspaceInner = root.querySelector(".workspace-inner");
  const setupGuideModal = root.querySelector("#setupGuideModal");
  const deletePackModal = root.querySelector("#deletePackModal");
  const uninstallModal = root.querySelector("#uninstallModal");
  const fileDialogScrim = root.querySelector("#fileDialogScrim");
  const pinFeedback = root.querySelector("#pinFeedback");

  function isAnyModalOpen() {
    return floatingOptions.open || floatingDisclaimer.open || !setupGuideModal.hidden || !deletePackModal.hidden || !uninstallModal.hidden;
  }

  // Prevent pointer clicks on buttons / switches / sliders from leaving sticky DOM
  // focus (and `:focus-visible` highlights) so Space / Enter immediately return to
  // keyboard previewing instead of re-triggering the last clicked control.
  // Intentional keyboard Tab navigation and text inputs (search, window size) stay intact.
  function blurActiveElement(exceptEl = null) {
    const active = document.activeElement;
    if (
      active instanceof HTMLElement &&
      active !== document.body &&
      active !== exceptEl
    ) {
      active.blur();
    }
  }

  dashboardShell?.addEventListener(
    "mousedown",
    (ev) => {
      if (ev.button !== 0) return;
      const target = ev.target instanceof Element ? ev.target : null;
      if (!target) return;

      const editable = target.closest(
        'input:not([type="range"]):not([type="button"]):not([type="submit"]):not([type="reset"]):not([type="checkbox"]):not([type="radio"]), textarea, [contenteditable="true"]',
      );
      if (editable) return;

      const control = target.closest(
        'button, input[type="range"], input[type="checkbox"], input[type="radio"], [role="switch"]',
      );
      blurActiveElement(null);
      // Native range controls need their default mouse-down action to drag.
      // The volume slider handles its own pointer interaction separately.
      if (control && isPointerBlurControl(control) && !control.matches('input[type="range"]')) {
        ev.preventDefault();
      }
    },
    true,
  );

  dashboardShell?.addEventListener("click", (ev) => {
    if (ev.detail === 0) return; // preserve keyboard-initiated Tab + Enter/Space focus
    const target = ev.target instanceof Element ? ev.target : null;
    const control = target?.closest?.(
      'button, input[type="range"], input[type="checkbox"], input[type="radio"], [role="switch"]',
    );
    if (control && document.activeElement === control) {
      control.blur();
    }
  });

  // EvhOS Settings-style launch entrance & exit animations (OutExpo pop-in + staggered groups)
  let entranceTimer = null;
  let closeAnimTimer = null;
  let isClosingWindow = false;
  let lastEntranceMs = 0;

  function playEntranceAnimation() {
    if (!dashboardShell) return;
    const now = performance.now();
    // Guard against duplicate back-to-back triggers (e.g. cold mount + shown event)
    // that would snap opacity back to 0 and cause a visible double flash.
    if (entranceTimer && now - lastEntranceMs < 260) {
      dashboardShell.classList.remove("is-pre-enter", "is-closing");
      return;
    }
    lastEntranceMs = now;
    isClosingWindow = false;
    if (closeAnimTimer) {
      clearTimeout(closeAnimTimer);
      closeAnimTimer = null;
    }
    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (reducedMotion) {
      dashboardShell.classList.remove("is-pre-enter", "is-closing", "is-entering");
      return;
    }
    if (entranceTimer) {
      clearTimeout(entranceTimer);
      entranceTimer = null;
    }
    // Keep the shell at opacity: 0 (`is-pre-enter`) across the reflow so WebKitGTK
    // never paints a full-opacity frame before `is-entering` takes over.
    dashboardShell.classList.add("is-pre-enter");
    dashboardShell.classList.remove("is-entering", "is-closing");
    void dashboardShell.offsetWidth;
    dashboardShell.classList.add("is-entering");
    dashboardShell.classList.remove("is-pre-enter");
    entranceTimer = setTimeout(() => {
      dashboardShell.classList.remove("is-entering");
      entranceTimer = null;
    }, 520);
  }

  function closeDashboardAnimated() {
    if (isClosingWindow) return;
    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const doClose = () => {
      isClosingWindow = false;
      if (isTauriRuntime()) {
        void api.closeDashboard().catch(() => currentTauriWindow()?.close?.().catch(() => {}));
      } else {
        void currentTauriWindow()?.close?.().catch(() => {});
      }
    };
    if (reducedMotion || !dashboardShell) {
      doClose();
      return;
    }
    isClosingWindow = true;
    if (entranceTimer) {
      clearTimeout(entranceTimer);
      entranceTimer = null;
    }
    dashboardShell.classList.remove("is-entering");
    void dashboardShell.offsetWidth;
    dashboardShell.classList.add("is-closing");
    closeAnimTimer = setTimeout(() => {
      closeAnimTimer = null;
      doClose();
    }, 175);
  }

  // Frameless floating window drag & 8-direction edge/corner resize.
  // On Linux Wayland layer-shell compositors (Hyprland, Sway, etc.) the layer
  // surface stays fixed at (0, 0) while we move/resize `.dashboard-shell` in
  // screen-space at native 60/120fps and tighten the Wayland input mask on
  // pointerup — matching Quickshell's `Main.qml` zero-jitter drag behavior.
  // On macOS, Windows, and X11/GNOME we use standard native floating OS windows.

  function applyLayerPanelRect() {
    if (!layerPanelMode || !dashboardShell) return;
    dashboardShell.style.left = `${layerRect.x}px`;
    dashboardShell.style.top = `${layerRect.y}px`;
    dashboardShell.style.width = `${layerRect.width}px`;
    dashboardShell.style.height = `${layerRect.height}px`;
    dashboardShell.style.setProperty("--shell-h", `${layerRect.height}px`);
  }

  function applyOverlayPlacement(placement) {
    if (!placement || !placement.layerShell) return;
    layerPanelMode = true;
    document.body.dataset.layerPanel = "true";
    for (const dragEl of root.querySelectorAll("[data-tauri-drag-region]")) {
      dragEl.removeAttribute("data-tauri-drag-region");
    }
    layerRect = {
      x: Math.round(placement.x),
      y: Math.round(placement.y),
      width: Math.round(placement.width),
      height: Math.round(placement.height),
      screenWidth: Math.round(placement.screenWidth || window.innerWidth || 1920),
      screenHeight: Math.round(placement.screenHeight || window.innerHeight || 1080),
    };
    applyLayerPanelRect();
  }

  function startLayerDrag(el, downEv) {
    const startX = layerRect.x;
    const startY = layerRect.y;
    const downX = downEv.clientX;
    const downY = downEv.clientY;
    const screenW = layerRect.screenWidth || window.innerWidth || 1920;
    const screenH = layerRect.screenHeight || window.innerHeight || 1080;

    let ended = false;
    let moved = false;
    let fullscreenEnabled = false;
    let fullscreenPromise = Promise.resolve();

    try {
      el.setPointerCapture(downEv.pointerId);
    } catch {
      // Ignore if pointer capture is unavailable
    }

    function onMove(ev) {
      if (ended) return;
      if (typeof ev.buttons === "number" && (ev.buttons & 1) === 0) {
        onEnd();
        return;
      }
      const dx = ev.clientX - downX;
      const dy = ev.clientY - downY;
      if (!moved && Math.abs(dx) < 2 && Math.abs(dy) < 2) return;
      moved = true;
      if (!fullscreenEnabled) {
        fullscreenEnabled = true;
        fullscreenPromise = api.setOverlayInputFullscreen(true).catch(() => {});
      }
      const nextX = Math.max(
        -layerRect.width + 120,
        Math.min(screenW - 120, Math.round(startX + dx)),
      );
      const nextY = Math.max(
        0,
        Math.min(screenH - 60, Math.round(startY + dy)),
      );
      if (nextX === layerRect.x && nextY === layerRect.y) return;
      layerRect.x = nextX;
      layerRect.y = nextY;
      applyLayerPanelRect();
    }

    function onEnd() {
      if (ended) return;
      ended = true;
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onEnd);
      window.removeEventListener("pointercancel", onEnd);
      window.removeEventListener("blur", onEnd);
      el.removeEventListener("lostpointercapture", onEnd);
      try {
        if (el.hasPointerCapture?.(downEv.pointerId)) {
          el.releasePointerCapture(downEv.pointerId);
        }
      } catch {
        // Ignore
      }
      if (moved || fullscreenEnabled) {
        void fullscreenPromise.finally(() => {
          void api
            .setOverlayRect(layerRect.x, layerRect.y, layerRect.width, layerRect.height, false)
            .catch(() => {});
        });
      }
    }

    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onEnd);
    window.addEventListener("pointercancel", onEnd);
    window.addEventListener("blur", onEnd);
    el.addEventListener("lostpointercapture", onEnd);
  }

  function startLayerResize(handle, dir, downEv) {
    const startX = layerRect.x;
    const startY = layerRect.y;
    const startW = layerRect.width;
    const startH = layerRect.height;
    const downX = downEv.clientX;
    const downY = downEv.clientY;
    const hasW = dir.includes("West");
    const hasE = dir.includes("East");
    const hasN = dir.includes("North");
    const hasS = dir.includes("South");

    let ended = false;
    let moved = false;
    let fullscreenEnabled = false;
    let fullscreenPromise = Promise.resolve();

    try {
      handle.setPointerCapture(downEv.pointerId);
    } catch {
      // Ignore
    }

    function onMove(ev) {
      if (ended) return;
      if (typeof ev.buttons === "number" && (ev.buttons & 1) === 0) {
        onEnd();
        return;
      }
      const dx = Math.round(ev.clientX - downX);
      const dy = Math.round(ev.clientY - downY);
      if (!moved && dx === 0 && dy === 0) return;
      moved = true;
      if (!fullscreenEnabled) {
        fullscreenEnabled = true;
        fullscreenPromise = api.setOverlayInputFullscreen(true).catch(() => {});
      }
      let nextX = startX;
      let nextY = startY;
      let nextW = startW;
      let nextH = startH;

      if (hasE) {
        nextW = Math.max(480, Math.min(3840, startW + dx));
      } else if (hasW) {
        const proposedW = Math.max(480, Math.min(3840, startW - dx));
        nextX = startX + (startW - proposedW);
        nextW = proposedW;
      }

      if (hasS) {
        nextH = Math.max(440, Math.min(2160, startH + dy));
      } else if (hasN) {
        const proposedH = Math.max(440, Math.min(2160, startH - dy));
        nextY = Math.max(0, startY + (startH - proposedH));
        nextH = startY + startH - nextY;
      }

      layerRect.x = nextX;
      layerRect.y = nextY;
      layerRect.width = nextW;
      layerRect.height = nextH;
      applyLayerPanelRect();
    }

    function onEnd() {
      if (ended) return;
      ended = true;
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onEnd);
      window.removeEventListener("pointercancel", onEnd);
      window.removeEventListener("blur", onEnd);
      handle.removeEventListener("lostpointercapture", onEnd);
      try {
        if (handle.hasPointerCapture?.(downEv.pointerId)) {
          handle.releasePointerCapture(downEv.pointerId);
        }
      } catch {
        // Ignore
      }
      if (moved || fullscreenEnabled) {
        void fullscreenPromise.finally(() => {
          void api
            .setOverlayRect(layerRect.x, layerRect.y, layerRect.width, layerRect.height, moved)
            .catch(() => {});
        });
      }
    }

    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onEnd);
    window.addEventListener("pointercancel", onEnd);
    window.addEventListener("blur", onEnd);
    handle.addEventListener("lostpointercapture", onEnd);
  }

  function startWindowDrag(el, ev) {
    if (ev.button !== 0 || ev.target.closest("button, input, a")) return;
    if (layerPanelMode || platformInfo?.layer_shell_active) {
      ev.preventDefault();
      startLayerDrag(el, ev);
    } else {
      ev.preventDefault();
      void currentTauriWindow()?.startDragging?.().catch(() => {});
    }
  }

  function bindDragArea(el) {
    el?.addEventListener("mousedown", (ev) => {
      if (!(layerPanelMode || platformInfo?.layer_shell_active)) {
        startWindowDrag(el, ev);
      }
    });
    el?.addEventListener("pointerdown", (ev) => {
      if (layerPanelMode || platformInfo?.layer_shell_active) {
        startWindowDrag(el, ev);
      }
    });
  }
  bindDragArea(workspaceHeader);
  bindDragArea(sidebarBrand);

  for (const handle of root.querySelectorAll(".resize-handle")) {
    // Native OS windows (Windows WebView2, macOS WKWebView, X11) respond most
    // reliably to `startResizeDragging` initiated during `mousedown`.
    handle.addEventListener("mousedown", (ev) => {
      if (ev.button !== 0) return;
      if (layerPanelMode || platformInfo?.layer_shell_active) return;
      const dir = handle.dataset.resize;
      if (!dir) return;
      ev.preventDefault();
      ev.stopPropagation();
      void currentTauriWindow()?.startResizeDragging?.(dir).catch(() => {});
    });

    // Wayland layer-shell panels resize smoothly in screen-space via pointer capture.
    handle.addEventListener("pointerdown", (ev) => {
      if (ev.button !== 0) return;
      if (!(layerPanelMode || platformInfo?.layer_shell_active)) return;
      const dir = handle.dataset.resize;
      if (!dir) return;
      ev.preventDefault();
      startLayerResize(handle, dir, ev);
    });
  }

  windowCloseBtn?.addEventListener("click", closeDashboardAnimated);

  // ── Flying Typed-Character Stream (keycap -> center-top of Thocci's stage -> drop & fade after 0.5s) ──
  const activeTypedTokens = [];

  function layoutTypedRow() {
    if (!workspaceInner || !stageCard || activeTypedTokens.length === 0) return;
    const wsRect = workspaceInner.getBoundingClientRect();
    const stageRect = stageCard.getBoundingClientRect();
    const stageCenterX = stageRect.left - wsRect.left + stageRect.width / 2;
    const targetY = stageRect.top - wsRect.top + Math.max(10, stageRect.height * 0.075);
    const maxRowW = Math.max(120, stageRect.width - 72);

    // Never allow characters to overflow the row area: drop oldest leftmost first
    let totalW = activeTypedTokens.reduce((sum, t) => sum + t.w, 0);
    while (totalW > maxRowW && activeTypedTokens.length > 1) {
      const oldest = activeTypedTokens[0];
      totalW -= oldest.w;
      dropTypedToken(oldest, { relayout: false });
    }

    let cursorX = stageCenterX - totalW / 2;
    for (const token of activeTypedTokens) {
      token.x = cursorX;
      token.y = targetY;
      cursorX += token.w;
      if (token.launched) {
        token.el.style.transform = `translate3d(${token.x.toFixed(1)}px, ${token.y.toFixed(1)}px, 0) scale(1)`;
      }
    }
  }

  function dropTypedToken(token, { relayout = true } = {}) {
    if (!token || token.dropping) return;
    token.dropping = true;
    if (token.timerId) {
      clearTimeout(token.timerId);
      token.timerId = null;
    }
    const idx = activeTypedTokens.indexOf(token);
    if (idx !== -1) {
      activeTypedTokens.splice(idx, 1);
    }

    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (reducedMotion) {
      token.el.remove();
    } else {
      token.el.classList.remove("is-flying");
      token.el.classList.add("is-dropping");
      token.el.style.transform = `translate3d(${token.x.toFixed(1)}px, ${(token.y + 22).toFixed(1)}px, 0) scale(0.86)`;
      token.el.style.opacity = "0";
      setTimeout(() => {
        token.el.remove();
      }, 240);
    }

    if (relayout) {
      layoutTypedRow();
    }
  }

  function spawnTypedChar({ char, action, keyRect }) {
    if (!typedFlyLayer || !workspaceInner || !stageCard) return;
    if (isAnyModalOpen()) return;

    if (action === "backspace") {
      const last = activeTypedTokens[activeTypedTokens.length - 1];
      if (last) dropTypedToken(last);
      return;
    }

    if (!char || char.length !== 1) return;

    const wsRect = workspaceInner.getBoundingClientRect();
    const stageRect = stageCard.getBoundingClientRect();
    if (stageRect.width < 40 || stageRect.height < 40) return;

    const isSpace = char === " ";
    const el = document.createElement("span");
    el.className = isSpace ? "typed-fly-char typed-fly-char--space" : "typed-fly-char";
    el.textContent = isSpace ? "\u00A0" : char;
    typedFlyLayer.appendChild(el);

    const measuredW = isSpace ? 13 : Math.max(8, el.getBoundingClientRect().width + 1);
    const token = {
      el,
      w: measuredW,
      x: 0,
      y: 0,
      launched: false,
      dropping: false,
      timerId: null,
    };

    activeTypedTokens.push(token);
    layoutTypedRow();

    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (reducedMotion) {
      token.launched = true;
      el.style.transform = `translate3d(${token.x.toFixed(1)}px, ${token.y.toFixed(1)}px, 0) scale(1)`;
      el.style.opacity = "1";
    } else {
      // Originate directly on top of the pressed keycap, hidden at origin so the
      // character only appears as it glides smoothly up into Thocci's center-top row.
      const originX = keyRect
        ? keyRect.left + keyRect.width / 2 - wsRect.left - measuredW / 2
        : token.x;
      const originY = keyRect
        ? keyRect.top - wsRect.top - 4
        : token.y + 36;

      el.style.transform = `translate3d(${originX.toFixed(1)}px, ${originY.toFixed(1)}px, 0) scale(0.38)`;
      el.style.opacity = "0";
      void el.offsetWidth;

      token.launched = true;
      el.classList.add("is-flying");
      el.style.transform = `translate3d(${token.x.toFixed(1)}px, ${token.y.toFixed(1)}px, 0) scale(1)`;
      el.style.opacity = "1";
    }

    // After 2s of this key being typed, drop and fade it out cleanly
    token.timerId = setTimeout(() => {
      dropTypedToken(token);
    }, 2000);
  }

  function clearTypedStream() {
    while (activeTypedTokens.length > 0) {
      const t = activeTypedTokens.pop();
      if (t.timerId) clearTimeout(t.timerId);
      t.el.remove();
    }
  }

  // ── 20s Trivia Typing Challenge mode toggle (pop Thocci out <-> pop Challenge in) ──
  let typingGame = null;
  let stageSwapping = false;
  let stageSwapTimer = null;
  let challengeSuspended = false;
  let dashboardHidden = false;
  let disabledSuspended = !status.running;
  let guideSuspended = false;
  let trinket = null;

  function syncStageSuspension() {
    const coreSuspended = challengeSuspended || dashboardHidden || disabledSuspended;
    stage?.setSuspended?.(coreSuspended);
    trinket?.setSuspended?.(coreSuspended || guideSuspended || sidebarView !== "settings");
  }

  function openTypingChallenge() {
    if (!status.running || typingGame || stageSwapping) return;
    stageSwapping = true;
    clearTypedStream();
    challengeSuspended = true;
    syncStageSuspension();
    if (challengeTriggerBtn) challengeTriggerBtn.hidden = true;

    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const mountGame = () => {
      stageCard.hidden = true;
      stageCard.classList.remove("stage-pop-out", "stage-pop-in");
      typingGameCard.hidden = false;
      typingGame = mountTypingGame(typingGameCard, {
        onBackToThocci: closeTypingChallenge,
      });
      if (!reducedMotion) {
        typingGameCard.classList.remove("stage-pop-out", "stage-pop-in");
        void typingGameCard.offsetWidth;
        typingGameCard.classList.add("stage-pop-in");
        stageSwapTimer = setTimeout(() => {
          typingGameCard.classList.remove("stage-pop-in");
          stageSwapping = false;
          stageSwapTimer = null;
        }, 250);
      } else {
        stageSwapping = false;
      }
    };

    if (reducedMotion) {
      mountGame();
      return;
    }

    stageCard.classList.remove("stage-pop-in");
    stageCard.classList.add("stage-pop-out");
    stageSwapTimer = setTimeout(mountGame, 175);
  }

  function closeTypingChallenge() {
    if (!typingGame || stageSwapping) return;
    stageSwapping = true;

    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const restoreThocci = () => {
      typingGame?.destroy();
      typingGame = null;
      typingGameCard.hidden = true;
      typingGameCard.classList.remove("stage-pop-out", "stage-pop-in");
      stageCard.hidden = false;
      challengeSuspended = false;
      syncStageSuspension();
      if (challengeTriggerBtn) challengeTriggerBtn.hidden = false;
      blurActiveElement(null);
      if (!reducedMotion) {
        stageCard.classList.remove("stage-pop-out", "stage-pop-in");
        void stageCard.offsetWidth;
        stageCard.classList.add("stage-pop-in");
        stageSwapTimer = setTimeout(() => {
          stageCard.classList.remove("stage-pop-in");
          stageSwapping = false;
          stageSwapTimer = null;
        }, 250);
      } else {
        stageSwapping = false;
      }
    };

    if (reducedMotion) {
      restoreThocci();
      return;
    }

    typingGameCard.classList.remove("stage-pop-in");
    typingGameCard.classList.add("stage-pop-out");
    stageSwapTimer = setTimeout(restoreThocci, 175);
  }

  challengeTriggerBtn?.addEventListener("click", openTypingChallenge);

  // Prevent Space / Backspace / slash / quote from scrolling or triggering focused controls while sprinting
  function handleTypingGameGuard(ev) {
    if (!typingGame || typingGame.getPhase() !== "playing") return;
    if (isAnyModalOpen()) return;
    const tag = ev.target?.tagName;
    if (tag === "INPUT" || tag === "TEXTAREA") return;
    if (ev.code === "Space" || ev.key === " " || ev.key === "'" || ev.key === "/" || ev.key === "Backspace") {
      ev.preventDefault();
    }
  }
  window.addEventListener("keydown", handleTypingGameGuard);

  // Mount live mascot stage, sidebar keycap trinket & modern MacBook interactive keyboard in parallel
  let keyboard;
  [stage, trinket, keyboard] = await Promise.all([
    mountMascotStage(stageCard, {
      initialTheme: resolvedTheme(),
      initialAnimated: prefs.animate_mascot,
    }),
    sidebarTrinketEl
      ? mountSidebarTrinket(sidebarTrinketEl, {
          initialAnimated: prefs.animate_mascot,
        })
      : Promise.resolve(null),
    mountInteractiveKeyboard(keyboardCard, {
      onVisualActivity() {
        if (!status.running) return;
        if (!typingGame && !stageSwapping && !isAnyModalOpen()) {
          stage.reactToKeystroke();
          trinket?.reactToKeystroke();
        }
      },
      onPointerAudition(code, kind) {
        if (!status.running || status.responsive === false) return;
        void api.playPreview(code, kind).catch((err) => {
          if (kind === "down") {
            setBanner("error", `Audio preview failed: ${String(err)}`);
          }
        });
      },
      onKeyTyped(info) {
        if (!status.running) return;
        if (typingGame) {
          if (!isAnyModalOpen()) {
            typingGame.handleInput(info);
          }
          return;
        }
        spawnTypedChar(info);
      },
    }),
  ]);

  // ── Banner / Feedback & In-App Updater helpers ────────────────────────────
  let bannerTimeout = null;
  let updateCheckTimer = null;
  let availableUpdate = null;
  let isCheckingUpdate = false;
  let isInstallingUpdate = false;

  keyboard.setGlobalInput(prefs.floating_keyboard);
  const unlistenVisualKeys = await listenEvent("thocci://visual-keys", (state) => {
    if (prefs.floating_keyboard) keyboard.setPhysicalSnapshot(state);
  });
  const unlistenFloatingError = await listenEvent("thocci://floating-error", (message) => {
    void reconcileAll();
    setBanner("error", String(message), { showGuide: true });
  });
  if (prefs.floating_keyboard) {
    keyboard.setPhysicalSnapshot(await api.floatingKeyboardSnapshot());
  }


  function setBanner(
    kind,
    text,
    { showGuide = false, showUpdate = false, autoClearMs = 0 } = {},
  ) {
    if (bannerTimeout) {
      clearTimeout(bannerTimeout);
      bannerTimeout = null;
    }
    banner = text ? { kind, text, showGuide, showUpdate } : null;
    renderBanner();
    if (autoClearMs > 0 && banner) {
      bannerTimeout = setTimeout(() => {
        banner = null;
        renderBanner();
      }, autoClearMs);
    }
  }

  async function runUpdateInstall() {
    if (isInstallingUpdate) return;
    isInstallingUpdate = true;
    const versionLabel = availableUpdate?.version ? `v${availableUpdate.version}` : "latest";
    setBanner("success", `Downloading Thocci ${versionLabel}…`);
    try {
      await api.installUpdate();
    } catch (err) {
      isInstallingUpdate = false;
      setBanner("error", `Update failed: ${String(err)}`);
    }
  }

  async function runUpdateCheck({ silent = false } = {}) {
    if (isCheckingUpdate || isInstallingUpdate) return null;
    isCheckingUpdate = true;
    try {
      const info = await api.checkForUpdate();
      if (info?.available && info.version) {
        availableUpdate = info;
        setBanner("success", `Thocci v${info.version} is available.`, {
          showUpdate: true,
        });
      } else {
        availableUpdate = null;
        if (!silent) {
          const cur = info?.currentVersion ? ` (v${info.currentVersion})` : "";
          setBanner("success", `Thocci is up to date${cur}.`, { autoClearMs: 4000 });
        }
      }
      return info;
    } catch (err) {
      if (!silent) {
        setBanner("warn", String(err), { autoClearMs: 6000 });
      }
      return null;
    } finally {
      isCheckingUpdate = false;
    }
  }

  function renderBanner() {
    if (!banner) {
      bannerSlot.hidden = true;
      bannerSlot.innerHTML = "";
      return;
    }
    bannerSlot.hidden = false;
    bannerSlot.innerHTML = `
      <div class="banner banner--${banner.kind}">
        <span>${escapeHtml(banner.text)}</span>
        <div class="banner-actions">
          ${banner.showUpdate ? `<button type="button" class="banner-btn" data-action="install-update" ${isInstallingUpdate ? "disabled" : ""}>${isInstallingUpdate ? "Updating…" : "Update & Restart"}</button>` : ""}
          ${banner.showGuide ? `<button type="button" class="banner-btn" data-action="guide">Setup guide</button>` : ""}
          <button type="button" class="banner-btn" data-action="dismiss" aria-label="Dismiss message">Dismiss</button>
        </div>
      </div>
    `;
    bannerSlot
      .querySelector('[data-action="install-update"]')
      ?.addEventListener("click", () => {
        void runUpdateInstall();
      });
    bannerSlot.querySelector('[data-action="guide"]')?.addEventListener("click", (ev) => {
      void openSetupGuide({ focusClose: ev.detail === 0 });
    });
    bannerSlot.querySelector('[data-action="dismiss"]')?.addEventListener("click", () => {
      setBanner(null, "");
    });
  }

  // ── Sidebar view & animated slide transition ──────────────────────────────
  function syncPaneInert() {
    const inSoundpacks = sidebarView === "soundpacks";
    settingsPane.inert = inSoundpacks;
    soundpacksPane.inert = !inSoundpacks;
    settingsPane.setAttribute("aria-hidden", inSoundpacks ? "true" : "false");
    soundpacksPane.setAttribute("aria-hidden", inSoundpacks ? "false" : "true");
    syncStageSuspension();
  }

  function setSidebarView(nextView, { animate = true, manageFocus = true } = {}) {
    if (sidebarView === nextView) {
      syncPaneInert();
      if (manageFocus && nextView === "soundpacks") {
        spSearchInput.focus({ preventScroll: true });
      }
      return;
    }

    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (!animate || reducedMotion) {
      sidebarContainer.setAttribute("data-transition", "none");
    } else {
      sidebarContainer.setAttribute(
        "data-transition",
        nextView === "soundpacks" ? "opening" : "closing",
      );
    }

    sidebarView = nextView;
    sidebarContainer.scrollLeft = 0;
    sidebarContainer.setAttribute("data-view", sidebarView);
    syncPaneInert();

    if (sidebarView === "soundpacks") {
      if (catalogDirty) {
        renderCatalogList({ force: true });
      }
      if (!searchQuery.trim()) {
        spListScroll.scrollTop = 0;
      }
    }

    if (manageFocus) {
      if (sidebarView === "soundpacks") {
        spSearchInput.focus({ preventScroll: true });
        if (searchQuery.trim()) {
          scrollActivePackIntoView();
        }
      } else {
        browseSoundpacksBtn.focus({ preventScroll: true });
      }
    }
  }

  syncPaneInert();

  // ── Status & Catalog rendering ────────────────────────────────────────────
  function findPackById(id) {
    return catalog.find((p) => p.id === id) || null;
  }

  function updateVolumeUi(percent) {
    const clamped = Math.max(0, Math.min(100, Math.round(percent)));
    const ratio = clamped / 100;
    volumeSlider.value = String(clamped);
    volumeSlider.setAttribute("aria-valuetext", `${clamped} percent`);
    if (volumeControl) {
      volumeControl.style.setProperty("--vol-pct", `${clamped}%`);
      volumeControl.style.setProperty("--vol-ratio", ratio.toFixed(4));
    }
    for (const dot of volumeDots) {
      const step = Number(dot.dataset.step);
      dot.setAttribute("data-filled", clamped >= step ? "true" : "false");
    }
    volumeValue.textContent = `${clamped}%`;
  }

  function renderStatus() {
    const enabled = Boolean(status.running);
    enableToggle.setAttribute("aria-checked", enabled ? "true" : "false");
    if (dashboardShell) {
      dashboardShell.dataset.thocciEnabled = enabled ? "true" : "false";
    }
    disabledSuspended = !enabled;
    syncStageSuspension();
    keyboard.setEnabled(enabled);

    volumeSlider.disabled = !enabled;
    browseSoundpacksBtn.disabled = !enabled;
    importWavBtn.disabled = !enabled || isImporting;
    animateToggle.disabled = !enabled;
    floatingToggle.disabled = !enabled || floatingBusy;
    floatingToggle.title = enabled ? "Floating keyboard" : "Turn Thocci on to use the floating keyboard";
    stereoToggle.setAttribute("aria-checked", status.stereo ? "true" : "false");
    stereoToggle.disabled = isSavingStereo;
    themeToggleBtn.disabled = !enabled;
    if (challengeTriggerBtn) challengeTriggerBtn.disabled = !enabled;
    spSearchInput.disabled = !enabled;

    if (!enabled) {
      clearTypedStream();
      if (typingGame) {
        closeTypingChallenge();
      }
      if (!deletePackModal.hidden && !isDeletingPack) {
        closeDeletePackModal({ restoreFocus: false });
      }
      if (sidebarView === "soundpacks") {
        setSidebarView("settings", { animate: true, manageFocus: false });
      }
    }

    if (!volumeDragging) {
      updateVolumeUi(status.volume);
    }

    const activeEntry = findPackById(status.pack);
    activePackSubtitle.textContent = activeEntry ? activeEntry.display_name : status.pack;

    if (status.running && status.responsive === false) {
      setBanner(
        "warn",
        `Background engine (pid ${status.pid ?? "?"}) is not responding to status queries yet.`,
        { showGuide: true },
      );
    }

    renderCatalogList();
  }

  let pinFeedbackTimer = null;
  let pinMutationChain = Promise.resolve();

  function showPinFeedback(message, durationMs = 3400) {
    if (!pinFeedback) return;
    if (pinFeedbackTimer) {
      clearTimeout(pinFeedbackTimer);
      pinFeedbackTimer = null;
    }
    pinFeedback.hidden = false;
    pinFeedback.textContent = message;
    if (durationMs > 0) {
      pinFeedbackTimer = setTimeout(() => {
        pinFeedbackTimer = null;
        pinFeedback.hidden = true;
        pinFeedback.textContent = "";
      }, durationMs);
    }
  }

  function togglePin(packId) {
    if (!packId) return;
    pinMutationChain = pinMutationChain.then(async () => {
      const resolvedPins = resolvePinnedPacks(prefs.pinned_packs, catalog);
      const currentlyPinned = resolvedPins.some((p) => p.id === packId);
      try {
        const result = await api.setPackPinned(packId, !currentlyPinned);
        if (result?.prefs) {
          prefs = {
            ...prefs,
            ...result.prefs,
            pinned_packs: Array.isArray(result.prefs.pinned_packs)
              ? [...result.prefs.pinned_packs]
              : [],
          };
        }
        if (result?.status === "limit") {
          showPinFeedback(PIN_LIMIT_MESSAGE);
          return;
        }
        renderCatalogList();
      } catch (err) {
        const confirmed = await api.getUiPrefs().catch(() => null);
        if (confirmed) {
          prefs = {
            ...prefs,
            ...confirmed,
            pinned_packs: Array.isArray(confirmed.pinned_packs) ? [...confirmed.pinned_packs] : [],
          };
        }
        renderCatalogList();
        setBanner("error", `Could not save pinned soundpacks: ${String(err)}`);
      }
    });
  }

  function renderCatalogList({ force = false } = {}) {
    if (!force && sidebarView !== "soundpacks") {
      catalogDirty = true;
      return;
    }
    catalogDirty = false;
    const filtered = filterCatalog(catalog, searchQuery);
    const isSearching = searchQuery.trim().length > 0;
    const resolvedPins = resolvePinnedPacks(prefs.pinned_packs, catalog);
    const pinnedSet = new Set(resolvedPins.map((pack) => pack.id));
    const filteredById = new Map(filtered.map((pack) => [pack.id, pack]));
    const matchingFavourites = resolvedPins
      .map((pack) => filteredById.get(pack.id))
      .filter(Boolean);

    if (filtered.length === 0 && isSearching) {
      replaceCards(
        spListScroll,
        `
        <div class="sp-empty">
          <p class="sp-empty-text">No soundpacks match “${escapeHtml(searchQuery.trim())}”.</p>
          <button id="spEmptyClearBtn" type="button" class="sp-empty-clear">Clear search</button>
        </div>
      `,
        spSearchInput,
      );
      spListScroll.querySelector("#spEmptyClearBtn")?.addEventListener("click", () => {
        searchQuery = "";
        spSearchInput.value = "";
        spSearchClear.hidden = true;
        renderCatalogList();
        spSearchInput.focus();
      });
      return;
    }

    const renderCard = (pack, { allowDelete = false } = {}) =>
      renderPackCard(pack, status.pack, pinnedSet.has(pack.id), {
        disabled: isSwitchingPack || isDeletingPack,
        pinDisabled: isDeletingPack,
        allowDelete,
        deleteDisabled: isDeletingPack,
      });

    const favouritesHtml =
      !isSearching || matchingFavourites.length > 0
        ? `
      <section class="sp-section" aria-label="Favourites">
        <div class="sp-section-header">
          <span class="favourites-label">${iconMarkup("pin-filled")}Favourites</span>
          <span class="favourites-count" title="${resolvedPins.length} of ${MAX_PINNED_PACKS} pinned">
            ${resolvedPins.length} / ${MAX_PINNED_PACKS}
          </span>
        </div>
        ${
          matchingFavourites.length > 0
            ? matchingFavourites.map((pack) => renderCard(pack)).join("")
            : `<div class="sp-empty"><p class="sp-empty-text">Pin a soundpack to add it here.</p></div>`
        }
      </section>
    `
        : "";

    const sections = groupCatalogBySource(filtered);
    const totals = isSearching ? groupCatalogBySource(catalog) : sections;
    const sectionsHtml = Array.from(sections, ([source, items]) => {
      const total = totals.get(source).length;
      const countLabel = isSearching ? `${items.length} / ${total}` : String(total);
      return `
        <section class="sp-section" aria-label="${escapeHtml(source)} soundpacks">
          <div class="sp-section-header">
            <span>${escapeHtml(source)}</span>
            <span>${escapeHtml(countLabel)}</span>
          </div>
          ${items.map((pack) => renderCard(pack, { allowDelete: pack.origin === "imported" })).join("")}
        </section>
      `;
    });

    replaceCards(spListScroll, favouritesHtml + sectionsHtml.join(""), spSearchInput);
  }

  spListScroll.addEventListener("click", (event) => {
    const target = event.target instanceof Element ? event.target : null;
    if (!target) return;
    const deleteBtn = target.closest("[data-delete-id]");
    if (deleteBtn && !deleteBtn.disabled) {
      const packId = deleteBtn.dataset.deleteId;
      if (packId) openDeletePackModal(packId, { focusCancel: event.detail === 0 });
      return;
    }
    const pinBtn = target.closest("[data-pin-id]");
    if (pinBtn && !pinBtn.disabled) {
      void togglePin(pinBtn.dataset.pinId);
      return;
    }
    const packBtn = target.closest("[data-pack-id]");
    if (packBtn && !packBtn.disabled) {
      const packId = packBtn.dataset.packId;
      if (packId) void selectPack(packId);
    }
  });

  function scrollActivePackIntoView() {
    const activeBtn = spListScroll.querySelector('.sp-item[aria-current="true"]');
    if (!activeBtn) return;
    // Scroll vertically within spListScroll only — never scroll outer sidebar panes horizontally.
    const top = activeBtn.offsetTop;
    const bottom = top + activeBtn.offsetHeight;
    if (top < spListScroll.scrollTop) {
      spListScroll.scrollTop = Math.max(0, top - 8);
    } else if (bottom > spListScroll.scrollTop + spListScroll.clientHeight) {
      spListScroll.scrollTop = bottom - spListScroll.clientHeight + 8;
    }
  }

  // ── Engine Mutations (serialized & reconciled) ────────────────────────────
  async function reconcileAll() {
    try {
      const [freshCatalog, freshStatus, freshPrefs] = await Promise.all([
        api.listPackCatalog(),
        api.getStatus(),
        api.getUiPrefs().catch(() => null),
      ]);
      catalog = freshCatalog;
      status = freshStatus;
      if (freshPrefs) {
        const prevFloating = prefs.floating_keyboard;
        prefs = {
          ...prefs,
          ...freshPrefs,
          pinned_packs: Array.isArray(freshPrefs.pinned_packs) ? [...freshPrefs.pinned_packs] : [],
        };
        applyTheme();
        floatingToggle.setAttribute("aria-checked", prefs.floating_keyboard ? "true" : "false");
        if (prevFloating !== prefs.floating_keyboard) keyboard.setGlobalInput(prefs.floating_keyboard);
        if (prefs.floating_keyboard) keyboard.setPhysicalSnapshot(await api.floatingKeyboardSnapshot());
        animateToggle.setAttribute("aria-checked", prefs.animate_mascot ? "true" : "false");
        stage.setAnimated(prefs.animate_mascot);
        trinket?.setAnimated(prefs.animate_mascot);
      }
      renderStatus();
    } catch (err) {
      setBanner("error", `Could not read engine state: ${String(err)}`);
    }
  }

  async function selectPack(packId) {
    if (isSwitchingPack) return;
    isSwitchingPack = true;
    renderCatalogList();

    try {
      const confirmed = await api.setPack(packId);
      status = confirmed;
      renderStatus();
      // Audition one gentle centered key sample from the confirmed pack only when enabled
      if (confirmed.running && confirmed.responsive !== false) {
        void api.playPreview(null, "down").catch(() => {});
      }
    } catch (err) {
      const fresh = await api.getStatus().catch(() => status);
      status = fresh;
      renderStatus();
      setBanner("error", String(err));
    } finally {
      isSwitchingPack = false;
      renderCatalogList();
    }
  }

  enableToggle.addEventListener("click", async () => {
    if (isTogglingEngine) return;
    isTogglingEngine = true;
    enableToggle.disabled = true;
    setBanner(null, "");

    try {
      const confirmed = await api.toggleDaemon();
      status = confirmed;
      renderStatus();
    } catch (err) {
      const raw = String(err);
      const needsPermission = /permission|input monitoring|input.*group|event tap|\/dev\/input/i.test(raw);
      const fresh = await api.getStatus().catch(() => status);
      status = fresh;
      renderStatus();
      setBanner("error", raw, { showGuide: needsPermission });
    } finally {
      isTogglingEngine = false;
      enableToggle.disabled = false;
    }
  });

  // Coalesced volume updates during drag + guaranteed final flush on change/release
  let volumeDebounceTimer = null;
  let volumeInFlight = false;
  let queuedVolume = null;

  async function flushVolume(level) {
    if (volumeInFlight) {
      queuedVolume = level;
      return;
    }
    volumeInFlight = true;
    queuedVolume = null;
    try {
      const confirmed = await api.setVolume(level);
      status = confirmed;
      if (!volumeDragging) {
        updateVolumeUi(status.volume);
      }
    } catch (err) {
      setBanner("warn", String(err), { showGuide: true });
      const fresh = await api.getStatus().catch(() => status);
      status = fresh;
      if (!volumeDragging) updateVolumeUi(status.volume);
    } finally {
      volumeInFlight = false;
      if (queuedVolume !== null) {
        const next = queuedVolume;
        queuedVolume = null;
        void flushVolume(next);
      }
    }
  }

  // Magnetic 20-step dot snapping (0/20/40/60/80/100) + smooth free hold-and-drag
  const VOLUME_STOPS = [0, 20, 40, 60, 80, 100];
  let volPointerDownX = 0;
  let volPointerMoved = false;

  function applyVolumeMagnet(rawVal, threshold) {
    let best = rawVal;
    let bestDist = threshold + 1;
    for (const stop of VOLUME_STOPS) {
      const dist = Math.abs(rawVal - stop);
      if (dist <= threshold && dist < bestDist) {
        best = stop;
        bestDist = dist;
      }
    }
    return best;
  }

  function valueFromVolumePointer(clientX) {
    const rect = volumeControl.getBoundingClientRect();
    const thumbW = 38;
    const travel = Math.max(1, rect.width - thumbW);
    const ratio = Math.max(0, Math.min(1, (clientX - rect.left - thumbW / 2) / travel));
    return Math.round(ratio * 100);
  }

  function scheduleVolumeFlush(val) {
    if (volumeDebounceTimer) clearTimeout(volumeDebounceTimer);
    volumeDebounceTimer = setTimeout(() => {
      volumeDebounceTimer = null;
      void flushVolume(val);
    }, 85);
  }

  volumeSlider.addEventListener("pointerdown", (ev) => {
    if (!status.running) return;
    if (ev.pointerType === "mouse" && ev.button !== 0) return;
    ev.preventDefault();
    volumeDragging = true;
    volPointerDownX = ev.clientX;
    volPointerMoved = false;
    volumeControl?.setAttribute("data-dragging", "true");
    volumeControl?.setAttribute("data-snapping", "true");
    try {
      volumeSlider.setPointerCapture(ev.pointerId);
    } catch {
      // Ignore
    }
    // Immediate click/tap near any 20-step dot magnets cleanly onto it
    const raw = valueFromVolumePointer(ev.clientX);
    const val = applyVolumeMagnet(raw, 7);
    updateVolumeUi(val);
    scheduleVolumeFlush(val);
  });

  volumeSlider.addEventListener("pointermove", (ev) => {
    if (!volumeDragging) return;
    if (!volPointerMoved && Math.abs(ev.clientX - volPointerDownX) >= 4) {
      volPointerMoved = true;
      volumeControl?.setAttribute("data-snapping", "false");
    }
    if (!volPointerMoved) return;
    // Free continuous drag with a subtle ±2 magnetic detent over the 20-step dots
    const raw = valueFromVolumePointer(ev.clientX);
    const val = applyVolumeMagnet(raw, 2);
    if (val !== Number(volumeSlider.value)) {
      updateVolumeUi(val);
      scheduleVolumeFlush(val);
    }
  });

  const endVolumeDrag = (ev) => {
    if (!volumeDragging) return;
    volumeDragging = false;
    volumeControl?.setAttribute("data-dragging", "false");
    volumeControl?.setAttribute("data-snapping", "false");
    if (ev && typeof ev.pointerId === "number") {
      try {
        volumeSlider.releasePointerCapture(ev.pointerId);
      } catch {
        // Ignore
      }
    }
    const val = Number(volumeSlider.value);
    if (volumeDebounceTimer) {
      clearTimeout(volumeDebounceTimer);
      volumeDebounceTimer = null;
    }
    if (document.activeElement === volumeSlider) {
      volumeSlider.blur();
    }
    void flushVolume(val);
  };
  volumeSlider.addEventListener("pointerup", endVolumeDrag);
  volumeSlider.addEventListener("pointercancel", endVolumeDrag);

  // Keyboard accessibility (ArrowLeft/Right, Home/End, PageUp/PageDown)
  volumeSlider.addEventListener("input", () => {
    if (volumeDragging) return;
    const val = Number(volumeSlider.value);
    updateVolumeUi(val);
    scheduleVolumeFlush(val);
  });

  volumeSlider.addEventListener("change", () => {
    if (volumeDragging) return;
    const val = Number(volumeSlider.value);
    updateVolumeUi(val);
    if (volumeDebounceTimer) {
      clearTimeout(volumeDebounceTimer);
      volumeDebounceTimer = null;
    }
    void flushVolume(val);
  });

  // Browse soundpacks & Back navigation
  browseSoundpacksBtn.addEventListener("click", (ev) => {
    if (!status.running) return;
    setSidebarView("soundpacks", { animate: true, manageFocus: ev.detail === 0 });
  });

  spBackBtn.addEventListener("click", (ev) => {
    setSidebarView("settings", { animate: true, manageFocus: ev.detail === 0 });
  });

  spSearchInput.addEventListener("keydown", (ev) => {
    if (ev.key === "Enter") {
      ev.preventDefault();
      spSearchInput.blur();
    }
  });

  spSearchInput.addEventListener("input", () => {
    searchQuery = spSearchInput.value;
    spSearchClear.hidden = searchQuery.length === 0;
    renderCatalogList();
  });

  spSearchClear.addEventListener("click", () => {
    searchQuery = "";
    spSearchInput.value = "";
    spSearchClear.hidden = true;
    renderCatalogList();
    spSearchInput.focus();
  });

  // Import WAV
  importWavBtn.addEventListener("click", async () => {
    if (!status.running || isImporting) return;
    isImporting = true;
    importWavBtn.disabled = true;
    importWavLabel.textContent = "Importing…";

    try {
      const result = await api.pickAndImportWav();
      if (result) {
        catalog = result.catalog;
        status = result.status;
        renderStatus();
        setSidebarView("soundpacks", { animate: true, manageFocus: false });
        // Automatically select the newly imported pack (preserving old pack if switch fails)
        await selectPack(result.imported.id);
        setBanner(
          "success",
          `Imported “${result.imported.display_name}” and added it to your library.`,
          { autoClearMs: 5000 },
        );
      }
    } catch (err) {
      setBanner("error", `WAV import failed: ${String(err)}`);
    } finally {
      isImporting = false;
      importWavBtn.disabled = false;
      importWavLabel.textContent = "Import WAV";
    }
  });

  // Animate Thocci toggle (persisted separately in ui-prefs.json via field-specific patch)
  animateToggle.addEventListener("click", async () => {
    if (!status.running) return;
    const nextVal = !prefs.animate_mascot;
    prefs = { ...prefs, animate_mascot: nextVal };
    animateToggle.setAttribute("aria-checked", nextVal ? "true" : "false");
    stage.setAnimated(nextVal);
    trinket?.setAnimated(nextVal);
    try {
      prefs = await api.saveUiPrefs({ animate_mascot: nextVal });
    } catch (err) {
      setBanner("error", `Could not save animation preference: ${String(err)}`);
    }
  });

  async function changeFloating(enabled, acknowledged = false) {
    if (floatingBusy || !status.running) return;
    floatingBusy = true;
    floatingToggle.disabled = true;
    try {
      const saved = await api.setFloatingKeyboard(enabled, acknowledged);
      if (prefs.floating_keyboard !== saved.floating_keyboard) keyboard.setGlobalInput(saved.floating_keyboard);
      prefs = saved;
      if (prefs.floating_keyboard) keyboard.setPhysicalSnapshot(await api.floatingKeyboardSnapshot());
      floatingToggle.setAttribute("aria-checked", prefs.floating_keyboard ? "true" : "false");
    } catch (err) {
      setBanner("error", String(err), { showGuide: true });
    } finally {
      floatingBusy = false;
      floatingToggle.disabled = !status.running;
    }
  }
  function requestFloatingSetup() {
    if (!status.running) {
      setBanner("warn", "Turn Thocci on to use the floating keyboard.");
      return;
    }
    if (floatingBusy || prefs.floating_keyboard) return;
    if ((prefs.floating_keyboard_ack_version || 0) < 1) {
      floatingDisclaimer.returnValue = "cancel";
      if (!floatingDisclaimer.open) floatingDisclaimer.showModal();
    } else {
      void changeFloating(true);
    }
  }
  floatingToggle.addEventListener("click", () => {
    if (floatingBusy || !status.running) return;
    if (!prefs.floating_keyboard && (prefs.floating_keyboard_ack_version || 0) < 1) {
      floatingDisclaimer.returnValue = "cancel";
      floatingDisclaimer.showModal();
    } else {
      void changeFloating(!prefs.floating_keyboard);
    }
  });
  floatingDisclaimer.addEventListener("close", () => {
    floatingToggle.focus({ preventScroll: true });
    if (floatingDisclaimer.returnValue === "enable") void changeFloating(true, true);
  });

  // Stereo audio toggle (persisted in core engine state; allowed even while playback is off)
  stereoToggle.addEventListener("click", async () => {
    if (isSavingStereo) return;
    isSavingStereo = true;
    stereoToggle.disabled = true;
    setBanner(null, "");

    try {
      const confirmed = await api.setStereo(!status.stereo);
      status = confirmed;
      renderStatus();
    } catch (err) {
      const fresh = await api.getStatus().catch(() => status);
      status = fresh;
      renderStatus();
      setBanner("error", String(err));
    } finally {
      isSavingStereo = false;
      stereoToggle.disabled = false;
    }
  });

  // GPU-composited circular bottom-left theme reveal (slow start -> steadily accelerating).
  // On Linux WebKitGTK, animating `clip-path` on a View Transition pseudo-element falls back
  // to Skia CPU rasterization (`SkiaCPUWorker`), so we use the pure GPU `transform` + `opacity`
  // circular wave instead. On WebView2/WKWebView we use scoped View Transitions with an atomic
  // CSS transition freeze so 150+ elements never fight the snapshot.
  const isWebKitGtk =
    typeof navigator !== "undefined" &&
    /Linux/i.test(navigator.userAgent || "") &&
    /AppleWebKit/i.test(navigator.userAgent || "") &&
    !/Chrome|Chromium/i.test(navigator.userAgent || "");

  let activeThemeAnim = null;
  let activeThemeWave = null;
  let themeTransitionSeq = 0;

  function setAnimationsPausedForTheme(paused) {
    stage?.setPaused?.(paused);
    trinket?.setPaused?.(paused);
  }

  function cleanupThemeTransition() {
    if (activeThemeAnim) {
      try {
        activeThemeAnim.cancel();
      } catch {
        // Ignore already-finished animation
      }
      activeThemeAnim = null;
    }
    if (activeThemeWave) {
      activeThemeWave.remove();
      activeThemeWave = null;
    }
    dashboardShell?.classList.remove("is-theme-vt");
    document.documentElement.classList.remove("is-theme-switching");
    setAnimationsPausedForTheme(false);
  }

  function runFallbackThemeWave(nextTheme, onDone) {
    const rect = dashboardShell.getBoundingClientRect();
    const maxRadius = Math.ceil(Math.hypot(rect.width, rect.height)) + 20;
    const targetScale = maxRadius / 50; // wave base circle has 50px radius (100x100)

    setAnimationsPausedForTheme(true);
    const wave = document.createElement("div");
    wave.className = "theme-wave-fallback";
    wave.style.background = nextTheme === "dark" ? "#111112" : "#FDFDFF";
    dashboardShell.appendChild(wave);
    activeThemeWave = wave;

    const expandAnim = wave.animate(
      [
        { transform: "translate3d(0, 0, 0) scale(0.01)" },
        { transform: `translate3d(0, 0, 0) scale(${targetScale.toFixed(3)})` },
      ],
      {
        duration: 280,
        easing: "cubic-bezier(0.45, 0, 0.9, 0.55)",
        fill: "forwards",
      },
    );
    activeThemeAnim = expandAnim;
    expandAnim.onfinish = () => {
      if (activeThemeAnim !== expandAnim) return;
      prefs = { ...prefs, theme: nextTheme };
      applyTheme({ atomic: true });
      const fadeAnim = wave.animate([{ opacity: 1 }, { opacity: 0 }], {
        duration: 150,
        easing: "ease-out",
        fill: "forwards",
      });
      activeThemeAnim = fadeAnim;
      fadeAnim.onfinish = () => {
        if (activeThemeAnim !== fadeAnim) return;
        cleanupThemeTransition();
        onDone?.();
      };
    };
  }

  function transitionTheme(nextTheme, onDone = null) {
    const prevTheme = resolvedTheme();
    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const seq = ++themeTransitionSeq;
    cleanupThemeTransition();

    if (prevTheme === nextTheme || reducedMotion || !dashboardShell) {
      prefs = { ...prefs, theme: nextTheme };
      applyTheme({ atomic: true });
      onDone?.();
      return;
    }

    if (!isWebKitGtk && typeof document.startViewTransition === "function") {
      const rect = dashboardShell.getBoundingClientRect();
      const maxRadius = Math.ceil(Math.hypot(rect.width, rect.height)) + 16;
      dashboardShell.classList.add("is-theme-vt");
      setAnimationsPausedForTheme(true);

      try {
        const vt = document.startViewTransition(() => {
          prefs = { ...prefs, theme: nextTheme };
          applyTheme({ atomic: true });
        });

        vt.ready
          .then(() => {
            if (seq !== themeTransitionSeq) return;
            const anim = document.documentElement.animate(
              {
                clipPath: [
                  "circle(0px at 0% 100%)",
                  `circle(${maxRadius}px at 0% 100%)`,
                ],
              },
              {
                duration: 460,
                easing: "cubic-bezier(0.45, 0, 0.9, 0.55)",
                pseudoElement: "::view-transition-new(thocci-window)",
              },
            );
            activeThemeAnim = anim;
          })
          .catch(() => {
            // View transition aborted or superseded
          });

        vt.finished.finally(() => {
          if (seq === themeTransitionSeq) {
            cleanupThemeTransition();
          }
          onDone?.();
        });
        return;
      } catch {
        dashboardShell.classList.remove("is-theme-vt");
        setAnimationsPausedForTheme(false);
      }
    }

    runFallbackThemeWave(nextTheme, onDone);
  }

  themeToggleBtn.addEventListener("click", () => {
    if (!status.running) return;
    const nextTheme = resolvedTheme() === "dark" ? "light" : "dark";
    transitionTheme(nextTheme, async () => {
      try {
        prefs = await api.saveUiPrefs({ theme: nextTheme });
      } catch (err) {
        setBanner("error", `Could not save theme preference: ${String(err)}`);
      }
    });
  });

  systemDarkQuery.addEventListener("change", () => {
    if (prefs.theme === null) applyTheme();
  });

  // ── Setup Guide Modal ─────────────────────────────────────────────────────
  let setupGuideOpenedByKeyboard = false;
  let modalAnimTimer = null;
  let isClosingModal = false;
  let setupGuideOpenSeq = 0;

  async function openSetupGuide({ focusClose = false, animate = true } = {}) {
    const openSeq = ++setupGuideOpenSeq;
    setupGuideOpenedByKeyboard = Boolean(focusClose);
    isClosingModal = false;
    guideSuspended = true;
    syncStageSuspension();
    if (modalAnimTimer) {
      clearTimeout(modalAnimTimer);
      modalAnimTimer = null;
    }
    if (!platformInfo) {
      platformInfo = await api.getPlatformInfo().catch(() => null);
      if (isClosingModal || openSeq !== setupGuideOpenSeq) return;
    }
    const info = platformInfo || {
      app_version: APP_RELEASE_NOTES.version,
      os: "desktop",
      arch: "",
      session_type: "unknown",
      tray_available: false,
      input_permission_ready: null,
      daemon_exe: "thocci",
      permission_title: "Keyboard access",
      permission_steps: ["Grant keyboard monitoring access for background sounds."],
    };

    const currentAppVersion =
      info.app_version || availableUpdate?.currentVersion || APP_RELEASE_NOTES.version;

    const permBadge =
      info.input_permission_ready === true
        ? "Ready"
        : info.input_permission_ready === false
          ? "Permission needed"
          : "Check System Settings";

    setupGuideModal.classList.remove("is-closing", "is-entering");
    setupGuideModal.hidden = false;
    setupGuideModal.innerHTML = `
      <div class="modal-card" role="dialog" aria-modal="true" aria-labelledby="setupGuideHeading">
        <header class="modal-header">
          <h2 id="setupGuideHeading" class="modal-title">Setup guide</h2>
          <button id="guideCloseTop" type="button" class="modal-close" aria-label="Close setup guide">×</button>
        </header>
        <div class="modal-body">
          ${renderSetupGuideReleaseSection(currentAppVersion)}

          <section class="guide-section">
            <h3>System status</h3>
            <div class="guide-diag-grid">
              <div class="guide-diag-item">
                <span class="guide-diag-label">Platform</span>
                <span class="guide-diag-value">${escapeHtml(info.os)} (${escapeHtml(info.arch)})</span>
              </div>
              <div class="guide-diag-item">
                <span class="guide-diag-label">Session / Tray</span>
                <span class="guide-diag-value">${escapeHtml(info.session_type || "standard")} · ${info.tray_available ? "Tray active" : "Home fallback"}</span>
              </div>
              <div class="guide-diag-item">
                <span class="guide-diag-label">Input access</span>
                <span class="guide-diag-value">${escapeHtml(permBadge)}</span>
              </div>
              <div class="guide-diag-item">
                <span class="guide-diag-label">Engine</span>
                <span class="guide-diag-value">${status.running ? `Running (pid ${status.pid ?? "?"})` : "Stopped"}</span>
              </div>
            </div>
          </section>

          <section class="guide-section">
            <h3>1. ${escapeHtml(info.permission_title)}</h3>
            <ol>
              ${info.permission_steps.map((step) => `<li>${escapeHtml(step)}</li>`).join("")}
            </ol>
            <p style="margin-top:8px">Capture executable: <code class="guide-code">${escapeHtml(info.daemon_exe)}</code></p>
          </section>

          <section class="guide-section">
            <h3>2. Soundpacks &amp; local WAV import</h3>
            <ul>
              <li>Enable Thocci to hear physical keystrokes or click any key on the keyboard to audition the active soundpack.</li>
              <li>Use <strong>Import WAV</strong> to add any local <code class="guide-code">.wav</code> clip (up to 10 s / 10 MB). Imported packs appear under <strong>Imported WAVs</strong>, work in both the GUI and <code class="guide-code">thocci</code> CLI, and can be deleted anytime from their card.</li>
              <li>Changes stay synchronized with the CLI: try <code class="guide-code">thocci status</code>, <code class="guide-code">thocci packs</code>, or <code class="guide-code">thocci volume 60</code>.</li>
            </ul>
          </section>

          <section class="guide-section">
            <h3>Default overlay window size</h3>
            <p>Set Thocci’s default floating size (or drag any window edge/corner to resize freely).</p>
            <div class="guide-size-row">
              <label for="guideWinW" class="sr-only">Default width</label>
              <input id="guideWinW" class="guide-size-input" type="number" min="480" max="3840" value="${escapeHtml(prefs.window_width ?? 1160)}" />
              <span style="color:var(--text-muted);font-size:12px">×</span>
              <label for="guideWinH" class="sr-only">Default height</label>
              <input id="guideWinH" class="guide-size-input" type="number" min="440" max="2160" value="${escapeHtml(prefs.window_height ?? 806)}" />
              <button id="guideSizeApply" type="button" class="btn-secondary" style="height:32px;padding:0 12px;font-size:12px">Apply</button>
              <button id="guideSizeReset" type="button" class="btn-secondary" style="height:32px;padding:0 10px;font-size:12px">Reset (1160×806)</button>
            </div>
          </section>

          <section class="guide-section">
            <h3>3. Recovery from common issues</h3>
            <ul>
              <li><strong>No sound while typing globally:</strong> Confirm <em>Enable Thocci</em> is on, Volume is above 0%, and keyboard input permission is granted for your OS.</li>
              <li><strong>Unresponsive engine:</strong> Toggle <em>Enable Thocci</em> off and back on, or run <code class="guide-code">thocci off &amp;&amp; thocci on</code>.</li>
              <li><strong>Audio device switched:</strong> Thocci automatically detects output device changes within two seconds.</li>
            </ul>
          </section>

          ${renderSetupGuideMacosTroubleshootingSection(info.os, info.daemon_exe)}

          ${renderSetupGuideUninstallSection(info)}

          ${renderSetupGuideCreditsSection()}
        </div>
        <footer class="modal-footer">
          <button id="guideQuitBtn" type="button" class="btn-danger-ghost">Quit Thocci</button>
          <div style="display:flex;gap:8px;flex-wrap:wrap;justify-content:flex-end">
            ${!info.tray_available ? `<button id="guideQuickActionsBtn" type="button" class="btn-secondary">Open Quick Actions</button>` : ""}
            <button id="guideUpdateBtn" type="button" class="btn-secondary">${availableUpdate?.version ? `Update to v${escapeHtml(availableUpdate.version)}` : "Check for updates"}</button>
            <button id="guideRefreshBtn" type="button" class="btn-secondary">Refresh status</button>
            <button id="guideDoneBtn" type="button" class="btn-primary">Done</button>
          </div>
        </footer>
      </div>
    `;

    const closeBtn = setupGuideModal.querySelector("#guideCloseTop");
    const doneBtn = setupGuideModal.querySelector("#guideDoneBtn");
    const refreshBtn = setupGuideModal.querySelector("#guideRefreshBtn");
    const updateBtn = setupGuideModal.querySelector("#guideUpdateBtn");
    const quickActionsBtn = setupGuideModal.querySelector("#guideQuickActionsBtn");
    const quitBtn = setupGuideModal.querySelector("#guideQuitBtn");
    const uninstallBtn = setupGuideModal.querySelector("#guideUninstallBtn");
    const winWInput = setupGuideModal.querySelector("#guideWinW");
    const winHInput = setupGuideModal.querySelector("#guideWinH");
    const sizeApplyBtn = setupGuideModal.querySelector("#guideSizeApply");
    const sizeResetBtn = setupGuideModal.querySelector("#guideSizeReset");

    sizeApplyBtn?.addEventListener("click", async () => {
      const w = Math.max(480, Math.min(3840, Math.round(Number(winWInput.value) || 1160)));
      const h = Math.max(440, Math.min(2160, Math.round(Number(winHInput.value) || 806)));
      try {
        prefs = await api.setWindowSize(w, h);
        winWInput.value = String(prefs.window_width ?? 1160);
        winHInput.value = String(prefs.window_height ?? 806);
      } catch (err) {
        setBanner("error", `Could not update window size: ${String(err)}`);
      }
    });

    sizeResetBtn?.addEventListener("click", async () => {
      try {
        prefs = await api.setWindowSize(null, null);
        winWInput.value = "1160";
        winHInput.value = "806";
      } catch (err) {
        setBanner("error", `Could not reset window size: ${String(err)}`);
      }
    });

    closeBtn.addEventListener("click", (ev) => closeSetupGuide({ restoreFocus: ev.detail === 0 }));
    doneBtn.addEventListener("click", (ev) => closeSetupGuide({ restoreFocus: ev.detail === 0 }));
    refreshBtn.addEventListener("click", async () => {
      platformInfo = await api.getPlatformInfo().catch(() => platformInfo);
      await reconcileAll();
      await openSetupGuide({ focusClose: false, animate: false });
    });
    updateBtn?.addEventListener("click", async () => {
      if (availableUpdate?.version) {
        closeSetupGuide({ restoreFocus: false });
        void runUpdateInstall();
        return;
      }
      updateBtn.disabled = true;
      updateBtn.textContent = "Checking…";
      const result = await runUpdateCheck({ silent: false });
      if (result?.available && result.version) {
        closeSetupGuide({ restoreFocus: false });
      } else if (updateBtn.isConnected) {
        updateBtn.disabled = false;
        updateBtn.textContent = "Up to date";
      }
    });
    quickActionsBtn?.addEventListener("click", () => {
      closeSetupGuide({ restoreFocus: false });
      void api.openQuickActions().catch(() => {});
    });
    quitBtn.addEventListener("click", () => {
      void api.quitApp().catch(() => {});
    });
    uninstallBtn?.addEventListener("click", (ev) => {
      openUninstallModal(info, { focusCancel: ev.detail === 0 });
    });

    setupGuideModal.querySelectorAll(".guide-credit-link").forEach((link) => {
      link.addEventListener("click", (ev) => {
        const href = link.getAttribute("href");
        if (!href || !isTauriRuntime()) return;
        ev.preventDefault();
        void api.openExternalUrl(href).catch((err) => {
          setBanner("error", `Could not open link: ${String(err)}`);
        });
      });
    });

    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (animate && !reducedMotion) {
      void setupGuideModal.offsetWidth;
      setupGuideModal.classList.add("is-entering");
      modalAnimTimer = setTimeout(() => {
        setupGuideModal.classList.remove("is-entering");
        modalAnimTimer = null;
      }, 520);
    }

    if (focusClose) {
      closeBtn.focus({ preventScroll: true });
    } else {
      blurActiveElement(null);
    }
  }

  function closeSetupGuide({ restoreFocus = false } = {}) {
    setupGuideOpenSeq += 1;
    if (setupGuideModal.hidden || isClosingModal) return;
    if (modalAnimTimer) {
      clearTimeout(modalAnimTimer);
      modalAnimTimer = null;
    }

    const finalizeClose = () => {
      isClosingModal = false;
      setupGuideModal.classList.remove("is-entering", "is-closing");
      setupGuideModal.hidden = true;
      setupGuideModal.innerHTML = "";
      guideSuspended = false;
      syncStageSuspension();
      if (restoreFocus) {
        setupGuideBtn.focus({ preventScroll: true });
      } else {
        blurActiveElement(null);
      }
    };

    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (reducedMotion) {
      finalizeClose();
      return;
    }

    isClosingModal = true;
    setupGuideModal.classList.remove("is-entering");
    void setupGuideModal.offsetWidth;
    setupGuideModal.classList.add("is-closing");
    modalAnimTimer = setTimeout(() => {
      modalAnimTimer = null;
      finalizeClose();
    }, 175);
  }

  setupGuideBtn.addEventListener("click", (ev) => {
    void openSetupGuide({ focusClose: ev.detail === 0 });
  });
  setupGuideModal.addEventListener("click", (ev) => {
    if (ev.target === setupGuideModal) closeSetupGuide({ restoreFocus: false });
  });

  // ── Delete Imported Soundpack Confirmation Modal ──────────────────────────
  let deleteModalOpenedByKeyboard = false;
  let deleteModalAnimTimer = null;
  let isClosingDeleteModal = false;
  let pendingDeletePackId = null;

  function openDeletePackModal(packId, { focusCancel = false } = {}) {
    if (isDeletingPack) return;
    const pack = findPackById(packId);
    if (!pack || pack.origin !== "imported") return;

    deleteModalOpenedByKeyboard = Boolean(focusCancel);
    pendingDeletePackId = pack.id;
    isClosingDeleteModal = false;
    if (deleteModalAnimTimer) {
      clearTimeout(deleteModalAnimTimer);
      deleteModalAnimTimer = null;
    }

    const isActivePack = status.pack === pack.id || status.saved_pack === pack.id;
    const defaultPack = findPackById("cherry-mx");
    const fallbackLabel = defaultPack ? defaultPack.display_name : "Cherry MX Black";

    deletePackModal.classList.remove("is-closing", "is-entering");
    deletePackModal.hidden = false;
    deletePackModal.innerHTML = `
      <div class="modal-card modal-card--compact" role="dialog" aria-modal="true" aria-labelledby="deletePackHeading">
        <header class="modal-header">
          <h2 id="deletePackHeading" class="modal-title modal-title--compact">Delete soundpack?</h2>
          <button id="deleteModalCloseTop" type="button" class="modal-close" aria-label="Cancel deleting soundpack">×</button>
        </header>
        <div class="modal-body modal-body--compact">
          <p class="delete-modal-copy">
            Remove <strong>${escapeHtml(pack.display_name)}</strong> from your Imported WAVs? This permanently deletes the imported soundpack from this device.
          </p>
          ${
            isActivePack
              ? `<p class="delete-modal-note">Because this soundpack is active, Thocci will switch back to <strong>${escapeHtml(fallbackLabel)}</strong>.</p>`
              : ""
          }
        </div>
        <footer class="modal-footer modal-footer--end">
          <button id="deleteModalCancelBtn" type="button" class="btn-secondary">Cancel</button>
          <button id="deleteModalConfirmBtn" type="button" class="btn-danger">Delete soundpack</button>
        </footer>
      </div>
    `;

    const closeTopBtn = deletePackModal.querySelector("#deleteModalCloseTop");
    const cancelBtn = deletePackModal.querySelector("#deleteModalCancelBtn");
    const confirmBtn = deletePackModal.querySelector("#deleteModalConfirmBtn");

    closeTopBtn?.addEventListener("click", (ev) => {
      if (!isDeletingPack) closeDeletePackModal({ restoreFocus: ev.detail === 0 });
    });
    cancelBtn?.addEventListener("click", (ev) => {
      if (!isDeletingPack) closeDeletePackModal({ restoreFocus: ev.detail === 0 });
    });
    confirmBtn?.addEventListener("click", () => {
      void confirmDeleteImportedPack(pack, { closeTopBtn, cancelBtn, confirmBtn });
    });

    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (!reducedMotion) {
      void deletePackModal.offsetWidth;
      deletePackModal.classList.add("is-entering");
      deleteModalAnimTimer = setTimeout(() => {
        deletePackModal.classList.remove("is-entering");
        deleteModalAnimTimer = null;
      }, 380);
    }

    if (focusCancel) {
      cancelBtn?.focus({ preventScroll: true });
    } else {
      blurActiveElement(null);
    }
  }

  function closeDeletePackModal({ restoreFocus = false, deleted = false } = {}) {
    if (deletePackModal.hidden || isClosingDeleteModal) return;
    if (deleteModalAnimTimer) {
      clearTimeout(deleteModalAnimTimer);
      deleteModalAnimTimer = null;
    }

    const restorePackId = pendingDeletePackId;
    const finalizeClose = () => {
      isClosingDeleteModal = false;
      pendingDeletePackId = null;
      deletePackModal.classList.remove("is-entering", "is-closing");
      deletePackModal.hidden = true;
      deletePackModal.innerHTML = "";
      if (restoreFocus && sidebarView === "soundpacks") {
        if (!deleted && restorePackId) {
          const escapedId =
            typeof CSS !== "undefined" && typeof CSS.escape === "function"
              ? CSS.escape(restorePackId)
              : String(restorePackId).replace(/["\\]/g, "\\$&");
          const sameBtn = spListScroll.querySelector(`[data-delete-id="${escapedId}"]`);
          if (sameBtn) {
            sameBtn.focus({ preventScroll: true });
            return;
          }
        }
        const nextFocus =
          spListScroll.querySelector("[data-delete-id]:not([disabled])") ||
          spListScroll.querySelector("[data-pack-id]:not([disabled])") ||
          spSearchInput;
        nextFocus?.focus?.({ preventScroll: true });
      } else {
        blurActiveElement(null);
      }
    };

    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (reducedMotion) {
      finalizeClose();
      return;
    }

    isClosingDeleteModal = true;
    deletePackModal.classList.remove("is-entering");
    void deletePackModal.offsetWidth;
    deletePackModal.classList.add("is-closing");
    deleteModalAnimTimer = setTimeout(() => {
      deleteModalAnimTimer = null;
      finalizeClose();
    }, 175);
  }

  async function confirmDeleteImportedPack(pack, { closeTopBtn, cancelBtn, confirmBtn }) {
    if (isDeletingPack) return;
    isDeletingPack = true;
    if (closeTopBtn) closeTopBtn.disabled = true;
    if (cancelBtn) cancelBtn.disabled = true;
    if (confirmBtn) {
      confirmBtn.disabled = true;
      confirmBtn.textContent = "Deleting…";
    }
    renderCatalogList();

    try {
      const result = await api.deleteImportedPack(pack.id);
      if (Array.isArray(result?.catalog)) {
        catalog = result.catalog;
      }
      if (result?.status) {
        status = result.status;
      }
      if (result?.prefs) {
        prefs = {
          ...prefs,
          ...result.prefs,
          pinned_packs: Array.isArray(result.prefs.pinned_packs) ? [...result.prefs.pinned_packs] : [],
        };
      }
      isDeletingPack = false;
      closeDeletePackModal({ restoreFocus: deleteModalOpenedByKeyboard, deleted: true });
      renderStatus();

      const deletedName = result?.deleted?.display_name || pack.display_name;
      if (result?.switched_to_default) {
        const activeEntry = findPackById(status.pack);
        const activeLabel = activeEntry ? activeEntry.display_name : status.pack;
        setBanner("success", `Deleted “${deletedName}” and switched back to ${activeLabel}.`, {
          autoClearMs: 5000,
        });
      } else {
        setBanner("success", `Deleted “${deletedName}” from your library.`, {
          autoClearMs: 4500,
        });
      }
    } catch (err) {
      isDeletingPack = false;
      closeDeletePackModal({ restoreFocus: deleteModalOpenedByKeyboard, deleted: false });
      await reconcileAll();
      setBanner("error", `Could not delete soundpack: ${String(err)}`);
    }
  }

  deletePackModal.addEventListener("click", (ev) => {
    if (ev.target === deletePackModal && !isDeletingPack) {
      closeDeletePackModal({ restoreFocus: false });
    }
  });

  // ── Uninstall Thocci Confirmation Modal ──────────────────────────────────
  let isUninstalling = false;
  let uninstallModalOpenedByKeyboard = false;
  let uninstallModalAnimTimer = null;
  let isClosingUninstallModal = false;

  function openUninstallModal(info, { focusCancel = false } = {}) {
    if (isUninstalling || !info?.uninstall?.supported) return;

    uninstallModalOpenedByKeyboard = Boolean(focusCancel);
    isClosingUninstallModal = false;
    if (uninstallModalAnimTimer) {
      clearTimeout(uninstallModalAnimTimer);
      uninstallModalAnimTimer = null;
    }

    const summary =
      info.uninstall.summary ||
      "Thocci will stop its background sound engine and remove itself from this device.";
    const showDataToggle = info.uninstall.method !== "msi";

    uninstallModal.classList.remove("is-closing", "is-entering");
    uninstallModal.hidden = false;
    uninstallModal.innerHTML = `
      <div class="modal-card modal-card--compact" role="dialog" aria-modal="true" aria-labelledby="uninstallHeading">
        <header class="modal-header">
          <h2 id="uninstallHeading" class="modal-title modal-title--compact">Uninstall Thocci?</h2>
          <button id="uninstallModalCloseTop" type="button" class="modal-close" aria-label="Cancel uninstalling Thocci">×</button>
        </header>
        <div class="modal-body modal-body--compact">
          <p class="delete-modal-copy">${escapeHtml(summary)}</p>
          ${
            showDataToggle
              ? `<label class="uninstall-checkbox-row" for="uninstallRemoveDataCheck">
                   <input id="uninstallRemoveDataCheck" type="checkbox" checked />
                   <span>Also remove my settings and imported WAV soundpacks</span>
                 </label>`
              : ""
          }
        </div>
        <footer class="modal-footer modal-footer--end">
          <button id="uninstallModalCancelBtn" type="button" class="btn-secondary">Cancel</button>
          <button id="uninstallModalConfirmBtn" type="button" class="btn-danger">Uninstall Thocci</button>
        </footer>
      </div>
    `;

    const closeTopBtn = uninstallModal.querySelector("#uninstallModalCloseTop");
    const cancelBtn = uninstallModal.querySelector("#uninstallModalCancelBtn");
    const confirmBtn = uninstallModal.querySelector("#uninstallModalConfirmBtn");
    const removeDataCheck = uninstallModal.querySelector("#uninstallRemoveDataCheck");

    closeTopBtn?.addEventListener("click", (ev) => {
      if (!isUninstalling) closeUninstallModal({ restoreFocus: ev.detail === 0 });
    });
    cancelBtn?.addEventListener("click", (ev) => {
      if (!isUninstalling) closeUninstallModal({ restoreFocus: ev.detail === 0 });
    });
    confirmBtn?.addEventListener("click", () => {
      const keepData = removeDataCheck ? !removeDataCheck.checked : false;
      void confirmUninstallApp({ keepData, closeTopBtn, cancelBtn, confirmBtn });
    });

    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (!reducedMotion) {
      void uninstallModal.offsetWidth;
      uninstallModal.classList.add("is-entering");
      uninstallModalAnimTimer = setTimeout(() => {
        uninstallModal.classList.remove("is-entering");
        uninstallModalAnimTimer = null;
      }, 380);
    }

    if (focusCancel) {
      cancelBtn?.focus({ preventScroll: true });
    } else {
      blurActiveElement(null);
    }
  }

  function closeUninstallModal({ restoreFocus = false } = {}) {
    if (uninstallModal.hidden || isClosingUninstallModal) return;
    if (uninstallModalAnimTimer) {
      clearTimeout(uninstallModalAnimTimer);
      uninstallModalAnimTimer = null;
    }

    const finalizeClose = () => {
      isClosingUninstallModal = false;
      uninstallModal.classList.remove("is-entering", "is-closing");
      uninstallModal.hidden = true;
      uninstallModal.innerHTML = "";
      if (restoreFocus && !setupGuideModal.hidden) {
        setupGuideModal.querySelector("#guideUninstallBtn")?.focus?.({ preventScroll: true });
      } else {
        blurActiveElement(null);
      }
    };

    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (reducedMotion) {
      finalizeClose();
      return;
    }

    isClosingUninstallModal = true;
    uninstallModal.classList.remove("is-entering");
    void uninstallModal.offsetWidth;
    uninstallModal.classList.add("is-closing");
    uninstallModalAnimTimer = setTimeout(() => {
      uninstallModalAnimTimer = null;
      finalizeClose();
    }, 175);
  }

  async function confirmUninstallApp({ keepData, closeTopBtn, cancelBtn, confirmBtn }) {
    if (isUninstalling) return;
    isUninstalling = true;
    if (closeTopBtn) closeTopBtn.disabled = true;
    if (cancelBtn) cancelBtn.disabled = true;
    if (confirmBtn) {
      confirmBtn.disabled = true;
      confirmBtn.textContent = "Uninstalling…";
    }
    try {
      await api.uninstallApp(Boolean(keepData));
    } catch (err) {
      isUninstalling = false;
      closeUninstallModal({ restoreFocus: uninstallModalOpenedByKeyboard });
      closeSetupGuide({ restoreFocus: false });
      setBanner("error", `Could not uninstall Thocci: ${String(err)}`);
    }
  }

  uninstallModal.addEventListener("click", (ev) => {
    if (ev.target === uninstallModal && !isUninstalling) {
      closeUninstallModal({ restoreFocus: false });
    }
  });

  // Global keyboard shortcuts (Escape closes modal or Soundpacks sidebar)
  function handleDashboardKeyDown(ev) {
    if (floatingOptions.open || floatingDisclaimer.open) return;
    if (ev.key === "Escape") {
      if (!uninstallModal.hidden) {
        ev.preventDefault();
        if (!isUninstalling) {
          closeUninstallModal({ restoreFocus: uninstallModalOpenedByKeyboard });
        }
        return;
      }
      if (!deletePackModal.hidden) {
        ev.preventDefault();
        if (!isDeletingPack) {
          closeDeletePackModal({ restoreFocus: deleteModalOpenedByKeyboard });
        }
        return;
      }
      if (!setupGuideModal.hidden) {
        ev.preventDefault();
        closeSetupGuide({ restoreFocus: setupGuideOpenedByKeyboard });
        return;
      }
      if (document.activeElement === spSearchInput) {
        ev.preventDefault();
        spSearchInput.blur();
        return;
      }
      if (sidebarView === "soundpacks") {
        ev.preventDefault();
        setSidebarView("settings", { animate: true, manageFocus: false });
        return;
      }
      if (typingGame) {
        ev.preventDefault();
        closeTypingChallenge();
        return;
      }
      if (layerPanelMode) {
        ev.preventDefault();
        closeDashboardAnimated();
      }
    }
  }
  window.addEventListener("keydown", handleDashboardKeyDown);

  // Tauri live sync events & focus reconciliation (registered in parallel)
  const [
    unlistenState,
    unlistenCatalog,
    unlistenNavigate,
    unlistenPrefs,
    unlistenOverlay,
    unlistenShown,
    unlistenHidden,
    unlistenFileDialog,
    unlistenUpdateProgress,
  ] = await Promise.all([
    listenEvent("thocci://state-changed", (st) => {
      if (st) {
        status = st;
        renderStatus();
      }
    }),
    listenEvent("thocci://catalog-changed", (nextCat) => {
      if (Array.isArray(nextCat)) {
        catalog = nextCat;
        renderStatus();
      }
    }),
    listenEvent("thocci://navigate", (payload) => {
      if (payload?.view === "soundpacks") {
        setSidebarView("soundpacks", { animate: true, manageFocus: true });
      } else if (payload?.view === "settings") {
        setSidebarView("settings", { animate: true, manageFocus: true });
      } else if (payload?.view === "floating-keyboard") {
        setSidebarView("settings", { animate: true, manageFocus: true });
        requestFloatingSetup();
      }
      void reconcileAll();
    }),
    listenEvent("thocci://prefs-changed", (nextPrefs) => {
      if (nextPrefs) {
        const prevTheme = resolvedTheme();
        const prevFloating = prefs.floating_keyboard;
        const prevAnimate = prefs.animate_mascot;
        const prevPins = Array.isArray(prefs.pinned_packs) ? prefs.pinned_packs : [];
        const nextPins = Array.isArray(nextPrefs.pinned_packs) ? [...nextPrefs.pinned_packs] : [];
        const pinsChanged =
          prevPins.length !== nextPins.length || prevPins.some((id, i) => id !== nextPins[i]);

        prefs = {
          ...prefs,
          ...nextPrefs,
          pinned_packs: nextPins,
        };
        if (resolvedTheme() !== prevTheme) {
          applyTheme({ atomic: true });
        }
        if (prefs.floating_keyboard !== prevFloating) {
          floatingToggle.setAttribute("aria-checked", prefs.floating_keyboard ? "true" : "false");
          keyboard.setGlobalInput(prefs.floating_keyboard);
          if (prefs.floating_keyboard) void api.floatingKeyboardSnapshot().then((state) => keyboard.setPhysicalSnapshot(state)).catch(() => {});
        }
        if (prefs.animate_mascot !== prevAnimate) {
          animateToggle.setAttribute("aria-checked", prefs.animate_mascot ? "true" : "false");
          stage.setAnimated(prefs.animate_mascot);
          trinket?.setAnimated(prefs.animate_mascot);
        }
        if (pinsChanged) {
          renderCatalogList();
        }
      }
    }),
    listenEvent("thocci://overlay-placement", (placement) => {
      applyOverlayPlacement(placement);
    }),
    listenEvent("thocci://dashboard-shown", () => {
      dashboardHidden = false;
      syncStageSuspension();
      playEntranceAnimation();
      void reconcileAll();
    }),
    listenEvent("thocci://dashboard-hidden", () => {
      dashboardHidden = true;
      lastEntranceMs = 0;
      if (entranceTimer) {
        clearTimeout(entranceTimer);
        entranceTimer = null;
      }
      if (dashboardShell) {
        dashboardShell.classList.add("is-pre-enter");
        dashboardShell.classList.remove("is-entering", "is-closing");
      }
      syncStageSuspension();
    }),
    listenEvent("thocci://file-dialog-state", (isOpen) => {
      if (fileDialogScrim) {
        fileDialogScrim.hidden = !isOpen;
      }
    }),
    listenEvent("thocci://update-progress", (progress) => {
      if (!isInstallingUpdate || !progress) return;
      const versionLabel = availableUpdate?.version ? `v${availableUpdate.version}` : "latest";
      if (progress.phase === "installing") {
        setBanner("success", `Installing Thocci ${versionLabel} & restarting…`);
        return;
      }
      if (progress.total && progress.total > 0) {
        const pct = Math.min(100, Math.round((progress.downloaded / progress.total) * 100));
        setBanner("success", `Downloading Thocci ${versionLabel}… ${pct}%`);
      }
    }),
  ]);

  window.addEventListener("focus", () => {
    void reconcileAll();
  });

  // Apply already-loaded initial status/platform & trigger clean pop-in entrance
  renderStatus();
  playEntranceAnimation();

  if (!layerPanelMode && isTauriRuntime()) {
    void api
      .getOverlayPlacement()
      .then((placement) => {
        if (placement?.layerShell) {
          applyOverlayPlacement(placement);
        }
      })
      .catch(() => {});
  }

  if (initialRoute === "floating-keyboard") requestFloatingSetup();

  // Check silently for signed updates once per app session (not on every idle reopen)
  if (isTauriRuntime() && bootstrap?.should_check_update !== false) {
    updateCheckTimer = setTimeout(() => {
      updateCheckTimer = null;
      void runUpdateCheck({ silent: true });
    }, 3000);
  }

  return {
    destroy() {
      if (entranceTimer) clearTimeout(entranceTimer);
      if (closeAnimTimer) clearTimeout(closeAnimTimer);
      if (modalAnimTimer) clearTimeout(modalAnimTimer);
      if (deleteModalAnimTimer) clearTimeout(deleteModalAnimTimer);
      if (uninstallModalAnimTimer) clearTimeout(uninstallModalAnimTimer);
      if (stageSwapTimer) clearTimeout(stageSwapTimer);
      if (updateCheckTimer) clearTimeout(updateCheckTimer);
      if (pinFeedbackTimer) clearTimeout(pinFeedbackTimer);
      typingGame?.destroy();
      clearTypedStream();
      cleanupThemeTransition();
      window.removeEventListener("keydown", handleTypingGameGuard);
      window.removeEventListener("keydown", handleDashboardKeyDown);
      unlistenVisualKeys();
      unlistenFloatingError();
      floatingSettings.destroy();
      floatingDisclaimer.close();
      keyboard.destroy();
      stage.destroy();
      trinket?.destroy();
      unlistenOverlay();
      unlistenShown();
      unlistenHidden();
      unlistenFileDialog();
      unlistenUpdateProgress();
      unlistenState();
      unlistenCatalog();
      unlistenNavigate();
      unlistenPrefs();
    },
  };
}

function escapeHtml(text) {
  return String(text ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}
