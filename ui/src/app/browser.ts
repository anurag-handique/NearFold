// The window is drawn by a web component, which brings a browser's habits along: reload, print, find, zoom,
// going back, a page menu. None of them belongs in a Windows program. On Windows most are also switched off
// in the component itself (src-tauri/src/web.rs); this covers the rest, and Linux.

/** Ctrl with or without Shift. Editing keys (A, C, V, X, Y, Z, arrows, Backspace) are not among them. */
const WITH_CTRL = new Set([..."defghjlnoprstuw", "0", "+", "-", "=", "_", "f5"]);
/** Only with Shift, so that Ctrl+C stays copy. These open developer tools. */
const WITH_CTRL_SHIFT = new Set(["c", "i"]);
const ALONE = new Set(["f3", "f5", "f7", "f12"]);
const TEXT_BOXES = "textarea, input:not([type]), input[type=text], input[type=search], input[type=password], input[type=number]";

/** Keys held back from the web component only. A shortcut of the app may still use them. */
const held = new WeakSet<Event>();

export function isBrowserKey(event: Pick<KeyboardEvent, "key" | "ctrlKey" | "shiftKey" | "altKey">): boolean {
  const key = event.key.toLowerCase();
  if (ALONE.has(key) || key.startsWith("browser")) return true;
  // Ctrl with Alt is AltGr, which types characters on many keyboards.
  if (event.altKey) return !event.ctrlKey && ["arrowleft", "arrowright", "home"].includes(key);
  return event.ctrlKey && (WITH_CTRL.has(key) || (event.shiftKey && WITH_CTRL_SHIFT.has(key)));
}

/** True when something in the app has already used the key. */
export function taken(event: Event): boolean {
  return event.defaultPrevented && !held.has(event);
}

/** Marks the key as used, so that nothing else in the app acts on it too. */
export function take(event: Event): void {
  held.delete(event);
  event.preventDefault();
}

const inTextBox = (target: EventTarget | null): boolean => target instanceof Element && target.matches(TEXT_BOXES);

export function quietBrowser(): void {
  // Red underlines under file names and search words.
  document.documentElement.spellcheck = false;
  // Before anything in the app, which may stop a key from travelling further.
  window.addEventListener(
    "keydown",
    (event) => {
      if (!isBrowserKey(event) || event.defaultPrevented) return;
      event.preventDefault();
      held.add(event);
    },
    true,
  );
  // Text boxes keep their menu with Cut, Copy and Paste.
  document.addEventListener("contextmenu", (event) => {
    if (!inTextBox(event.target)) event.preventDefault();
  });
  document.addEventListener("dragstart", (event) => {
    if (!inTextBox(event.target)) event.preventDefault();
  });
  // Ctrl with the wheel zooms.
  window.addEventListener(
    "wheel",
    (event) => {
      if (event.ctrlKey) event.preventDefault();
    },
    { passive: false },
  );
  // The middle button scrolls by itself, and the side buttons go back and forward.
  for (const type of ["mousedown", "mouseup", "auxclick"] as const) {
    window.addEventListener(type, (event) => {
      if (event.button === 1 || event.button === 3 || event.button === 4) event.preventDefault();
    });
  }
}
