import { beforeAll, expect, test } from "vitest";
import { isBrowserKey, quietBrowser, take, taken } from "../src/app/browser";

beforeAll(quietBrowser);

const key = (name: string, extra: KeyboardEventInit = {}) =>
  new KeyboardEvent("keydown", { key: name, bubbles: true, cancelable: true, ...extra });
const ctrl = { ctrlKey: true };
const ctrlShift = { ctrlKey: true, shiftKey: true };

test("the browser's keys are held back", () => {
  const blocked = [
    key("R", ctrlShift),
    key("r", ctrl),
    key("F5"),
    key("p", ctrl),
    key("f", ctrl),
    key("F3"),
    key("I", ctrlShift),
    key("+", ctrl),
    key("-", ctrl),
    key("ArrowLeft", { altKey: true }),
    key("BrowserBack"),
  ];
  for (const event of blocked) {
    document.body.dispatchEvent(event);
    expect(event.defaultPrevented, event.key).toBe(true);
  }
});

test("editing keys, window keys and AltGr are left alone", () => {
  const free = [
    ...["a", "c", "v", "x", "z", "y", "ArrowLeft", "Backspace"].map((name) => key(name, ctrl)),
    key("V", ctrlShift),
    key("F4", { altKey: true }),
    key("e", { ctrlKey: true, altKey: true }),
    key("Tab"),
    key("r"),
  ];
  for (const event of free) expect(isBrowserKey(event), event.key).toBe(false);
});

test("the app may still use a held key, and only once", () => {
  const event = key("p", ctrlShift);
  document.body.dispatchEvent(event);
  expect(taken(event)).toBe(false);
  take(event);
  expect(taken(event)).toBe(true);
});

test("only text boxes have a right-click menu", () => {
  document.body.innerHTML = '<input type="search"><input type="checkbox"><textarea></textarea><p>name</p>';
  const held = [...document.body.children].map((element) => {
    const event = new MouseEvent("contextmenu", { bubbles: true, cancelable: true });
    element.dispatchEvent(event);
    return event.defaultPrevented;
  });
  expect(held).toEqual([false, true, false, true]);
});

test("zoom, autoscroll and the back button do nothing", () => {
  const wheel = new WheelEvent("wheel", { cancelable: true, bubbles: true });
  // The test page leaves Ctrl out of wheel events, which a browser does not.
  Object.defineProperty(wheel, "ctrlKey", { value: true });
  const events = [
    wheel,
    new MouseEvent("mousedown", { button: 1, cancelable: true, bubbles: true }),
    new MouseEvent("mouseup", { button: 3, cancelable: true, bubbles: true }),
  ];
  for (const event of events) {
    document.body.dispatchEvent(event);
    expect(event.defaultPrevented, event.type).toBe(true);
  }
});
