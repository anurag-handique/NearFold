import { expect, test } from "vitest";
import tauriConfig from "../../src-tauri/tauri.conf.json";
import page from "../index.html?raw";
import { followSystemTheme } from "../src/app/theme";
import { PRODUCT_NAME } from "../src/shared/product";

test("the name is the same in the interface, the page title and the app config", () => {
  expect(PRODUCT_NAME).toBe(tauriConfig.productName);
  expect(page).toContain(`<title>${PRODUCT_NAME}</title>`);
});

test("the theme follows the system, now and when it changes", () => {
  const root: { dataset: { theme?: string } } = { dataset: {} };
  const listeners: Array<(event: { matches: boolean }) => void> = [];
  followSystemTheme(root, {
    matches: true,
    addEventListener: (_type, listener) => listeners.push(listener),
  });
  expect(root.dataset.theme).toBe("dark");
  for (const listener of listeners) listener({ matches: false });
  expect(root.dataset.theme).toBe("light");
});
