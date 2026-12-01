/**
 * Bundled SVG loader & cache for icons, mascot layers, and keyboard glyphs.
 */

import { INLINE_ASSETS } from "../vendor/inline-assets.js";

const textCache = new Map(Object.entries(INLINE_ASSETS));

export async function loadTextAsset(relPath) {
  if (textCache.has(relPath)) {
    return textCache.get(relPath);
  }
  const resp = await fetch(relPath);
  if (!resp.ok) {
    throw new Error(`Failed to load asset ${relPath}: ${resp.status}`);
  }
  const text = await resp.text();
  textCache.set(relPath, text);
  return text;
}

export async function loadJsonAsset(relPath) {
  const raw = await loadTextAsset(relPath);
  return JSON.parse(raw);
}

const UI_ICONS = [
  "animate",
  "arrow-right",
  "back",
  "check",
  "chevron-right",
  "dark-mode",
  "import-wav",
  "keyboard-off",
  "keyboard",
  "light-mode",
  "power",
  "search",
  "settings",
  "setup-guide",
  "volume",
  "pin",
  "pin-filled",
  "trash",
];

const iconMap = new Map();
for (const name of UI_ICONS) {
  const key = `./vendor/icons/${name}.svg`;
  if (textCache.has(key)) {
    iconMap.set(name, textCache.get(key));
  }
}

export async function preloadUiIcons() {
  const missing = UI_ICONS.filter((name) => !iconMap.has(name));
  if (missing.length === 0) return;
  await Promise.all(
    missing.map(async (name) => {
      const svg = await loadTextAsset(`./vendor/icons/${name}.svg`);
      iconMap.set(name, svg);
    }),
  );
}

export function iconMarkup(name, extraClass = "") {
  const svg = iconMap.get(name) ?? "";
  const cls = extraClass ? `ui-icon ${extraClass}` : "ui-icon";
  return `<span class="${cls}" aria-hidden="true">${svg}</span>`;
}
