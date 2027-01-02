import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { StrictMode } from "react";
import { afterEach, expect, test, vi } from "vitest";
import { App } from "../src/app/App";
import { KEY_SETS, readKeys, writeKeys } from "../src/app/shortcuts";
import { Store } from "../src/app/store";
import { codeOf } from "../src/features/files/CodeText";
import { findSettings, sectionOf } from "../src/features/settings/find";
import { OVERVIEW_PARTS, readOrder, shownOf, writeOrder } from "../src/shared/arrange";
import { readLooks, writeLooks } from "../src/shared/folder-looks";
import * as fonts from "../src/shared/fonts";
import { changesFor, readProfiles, takeProfile } from "../src/shared/profiles";
import { SETTINGS, type SettingKey } from "../src/shared/settings";
import { SampleCore, allSettings } from "./sample-core";

const DOCUMENTS = "D:\\Documents";
const page = document.documentElement;
const button = (name: string | RegExp) => screen.getByRole("button", { name });

const rail = () => within(screen.getByRole("navigation", { name: "Screens" })).getAllByRole("button").map((each) => each.textContent);

async function open(section: string, settings: Record<string, string> = {}, prepare?: (core: SampleCore) => void) {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: allSettings({ "scan.onOpen": "off", ...settings }) });
  prepare?.(core);
  const user = userEvent.setup();
  render(
    <StrictMode>
      <App store={new Store(core)} />
    </StrictMode>,
  );
  await waitFor(() => expect(screen.queryByText("Opening the index")).toBeNull());
  await user.keyboard("{Control>},{/Control}");
  await user.click(within(screen.getByRole("navigation", { name: "Settings sections" })).getByRole("button", { name: section }));
  return { core, user };
}

async function expectAccessible() {
  const { violations } = await axe.run(document.body, { rules: { "color-contrast": { enabled: false }, region: { enabled: false } } });
  expect(violations.map(({ id, nodes }) => `${id}: ${nodes[0]?.html}`)).toEqual([]);
}

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

test("looks apply at once and are stored", async () => {
  const { core, user } = await open("Appearance");
  await expectAccessible();
  const choose = (group: string, name: string) => user.click(within(screen.getByRole("radiogroup", { name: group })).getByRole("radio", { name }));
  await choose("Row spacing", "Roomy");
  await choose("Corners", "Square");
  await choose("Icons", "Large");
  await choose("Scroll bars", "Wide");
  await choose("Line spacing in documents", "Wide");
  await choose("Outline of the selected control", "Thick");
  await user.click(screen.getByRole("switch", { name: "Larger buttons" }));
  await user.click(screen.getByRole("switch", { name: "Underline links" }));
  await user.selectOptions(screen.getByRole("combobox", { name: "Chart colours" }), "soft");
  await user.selectOptions(screen.getByRole("combobox", { name: "Code colours" }), "vivid");
  await user.selectOptions(screen.getByRole("combobox", { name: "Text size" }), "140");
  expect(page.dataset).toMatchObject({ density: "roomy", corners: "square", bigTargets: "on", underlineLinks: "on", codeColours: "vivid", chartColours: "soft" });
  expect(page.style.fontSize).toContain("140");
  expect(core.settings).toMatchObject({ "appearance.iconSize": "large", "appearance.scrollBars": "wide", "appearance.lineSpacing": "wide", "appearance.focus": "thick" });
});

test("a font is used only when this PC has it", async () => {
  vi.spyOn(fonts, "isInstalled").mockImplementation((name) => name === "Verdana");
  const { core, user } = await open("Appearance");
  const box = screen.getByRole("combobox", { name: "Font" });
  await user.type(box, "Verdan");
  screen.getByText("This PC has no font called “Verdan”");
  expect(core.settings["appearance.font"]).toBe("system");
  await user.type(box, "a");
  expect(core.settings["appearance.font"]).toBe("Verdana");
  expect(page.style.getPropertyValue("--font")).toContain("Verdana");
  await user.clear(box);
  expect(core.settings["appearance.font"]).toBe("system");
});

test("a folder gets a colour and an icon, which a removed folder loses", async () => {
  const { core, user } = await open("Appearance");
  await user.selectOptions(screen.getByRole("combobox", { name: `Colour of ${DOCUMENTS}` }), "plum");
  await user.selectOptions(screen.getByRole("combobox", { name: `Icon of ${DOCUMENTS}` }), "star");
  const id = core.roots[0]?.id ?? 0;
  expect(core.settings["appearance.folderLooks"]).toBe(`${id}:plum:star`);
  expect(writeLooks(readLooks(`${id}:plum:star 999:clay:star`), core.roots)).toBe(`${id}:plum:star`);
  await user.selectOptions(screen.getByRole("combobox", { name: `Colour of ${DOCUMENTS}` }), "none");
  expect(core.settings["appearance.folderLooks"]).toBe("none");
});

test("an order keeps what it names, and takes in what a newer version added", () => {
  const usual = ["a", "b", "c", "d"] as const;
  expect(shownOf("usual", usual)).toEqual(usual);
  expect(readOrder("c -a unknown c", usual)).toEqual([
    { id: "c", shown: true },
    { id: "d", shown: true },
    { id: "a", shown: false },
    { id: "b", shown: true },
  ]);
  expect(writeOrder(readOrder("usual", usual), usual)).toBe("usual");
  expect(writeOrder(readOrder("b -a", usual), usual)).toBe("b c d -a");
});

test("screens and parts of the Overview are hidden and put in order", async () => {
  const { core, user } = await open("Layout");
  await expectAccessible();
  expect(rail()[0]).toBe("Overview");
  await user.click(button("Move Files up"));
  await user.click(screen.getByRole("checkbox", { name: "Privacy" }));
  expect(rail().slice(0, 2)).toEqual(["Files", "Overview"]);
  expect(rail()).not.toContain("Privacy");
  expect(rail().at(-1)).toBe("Settings");
  // A hidden screen still opens with its shortcut.
  await user.keyboard("{Control>}5{/Control}");
  await screen.findByRole("heading", { level: 1, name: /Privacy/ });
  await user.keyboard("{Control>},{/Control}");
  await user.click(screen.getByRole("checkbox", { name: "Charts" }));
  expect(shownOf(core.settings["appearance.overviewParts"] ?? "", OVERVIEW_PARTS)).not.toContain("pies");
  await user.click(within(screen.getByRole("radiogroup", { name: "Navigation on the" })).getByRole("radio", { name: "Right" }));
  expect(page.dataset["railSide"]).toBe("right");
});

test("dragging the grip changes the order", async () => {
  const { core } = await open("Layout");
  const list = screen.getByRole("list", { name: "Screens in the navigation" });
  const lines = within(list).getAllByRole("listitem");
  lines.forEach((line, at) => {
    line.getBoundingClientRect = () => ({ top: at * 30, bottom: at * 30 + 30 }) as DOMRect;
  });
  const grip = lines[0]?.querySelector(".arrange-grip") as HTMLElement;
  grip.setPointerCapture = () => undefined;
  fireEvent.pointerDown(grip, { pointerId: 1, clientY: 10 });
  fireEvent.pointerMove(grip, { pointerId: 1, clientY: 70 });
  fireEvent.pointerUp(grip, { pointerId: 1, clientY: 70 });
  await waitFor(() => expect(core.settings["appearance.railItems"]).toMatch(/^files /));
});

test("the text size changes with the keys and stops at both ends", async () => {
  const { core, user } = await open("General");
  await user.keyboard("{Control>}={/Control}");
  expect(core.settings["appearance.textSize"]).toBe("110");
  for (let times = 0; times < 12; times += 1) await user.keyboard("{Control>}-{/Control}");
  expect(core.settings["appearance.textSize"]).toBe("80");
  await user.keyboard("{Control>}0{/Control}");
  expect(core.settings["appearance.textSize"]).toBe("100");
});

test("a setting is found by other words, opened, and put back", async () => {
  const { core, user } = await open("General", { "appearance.textSize": "130" });
  await user.type(screen.getByRole("textbox", { name: "Find a setting" }), "zoom");
  await user.click(button(/^Text size/));
  expect(document.activeElement).toBe(screen.getByRole("combobox", { name: "Text size" }));
  await user.click(button("Put back: Text size"));
  expect(core.settings["appearance.textSize"]).toBe("100");
  expect(screen.queryByRole("button", { name: "Put back: Text size" })).toBeNull();
  await user.type(screen.getByRole("textbox", { name: "Find a setting" }), "qwxyz");
  screen.getByText("No setting matches");
});

/** Every line that the search leads to must be there, or a click would lead to nothing. */
test("each setting that is found has its place on the page it is said to be on", async () => {
  const { user } = await open("General", { "appearance.theme": "times", "scan.schedule": "hours:6", "scan.ocr": "eng", "search.contents": "on", "assistant.on": "on" }, (core) => {
    core.documents = new Map();
    core.giveAi();
  });
  const words = new Set<SettingKey>();
  for (const key of Object.keys(SETTINGS) as SettingKey[]) for (const found of findSettings(SETTINGS[key].title, () => true)) words.add(found);
  const labels: Record<string, string> = { general: "General", appearance: "Appearance", layout: "Layout", search: "Search", ai: "AI", folders: "Folders and scans", performance: "Performance", notifications: "Notifications", privacy: "Privacy and data", shortcuts: "Shortcuts", about: "About" };
  const missing: string[] = [];
  for (const [section, label] of Object.entries(labels)) {
    await user.click(within(screen.getByRole("navigation", { name: "Settings sections" })).getByRole("button", { name: label }));
    for (const key of words) if (sectionOf(key) === section && !document.querySelector(`[data-setting="${key}"]`)) missing.push(key);
  }
  // Only in the window of the app, which has a title bar of its own.
  expect(missing).toEqual(["appearance.toolbar"]);
});

test("a page is reset after one more click, and only that page", async () => {
  const { core, user } = await open("Layout", { "appearance.railSide": "right", "appearance.theme": "forest" });
  await user.click(button("Reset this page"));
  expect(core.settings["appearance.railSide"]).toBe("right");
  await user.click(button("Put back"));
  await waitFor(() => expect(core.settings["appearance.railSide"]).toBe("left"));
  expect(core.settings["appearance.theme"]).toBe("forest");
});

test("profiles are saved, used and deleted, and hold nothing about privacy", async () => {
  const { core, user } = await open("General", { "appearance.theme": "forest" });
  await user.type(screen.getByRole("textbox", { name: "Name of a new profile" }), "Night{Enter}");
  const held = readProfiles(core.settings["general.profiles"] ?? "")["Night"] ?? {};
  expect(held["appearance.theme"]).toBe("forest");
  expect(Object.keys(held).some((key) => /^(?:privacy|scan|assistant|voice|general)\./.test(key))).toBe(false);
  screen.getByText("In use");
  core.settings["appearance.theme"] = "light";
  await user.keyboard("{Control>}={/Control}");
  await user.click(button("Use Night"));
  await waitFor(() => expect(core.settings).toMatchObject({ "appearance.textSize": "100" }));
  await expectAccessible();
  await user.click(button("Delete Night"));
  expect(core.settings["general.profiles"]).toBe("none");
  // What is not a setting of a profile is never taken from one.
  expect(changesFor({ "privacy.redactLogs": "off", "code.wrap": "on" }, allSettings({}))).toEqual([["code.wrap", "on"]]);
  expect(takeProfile(allSettings({}))["general.profiles"]).toBeUndefined();
});

test("Quick actions change a theme, and only lead to settings that protect something", async () => {
  const { core, user } = await open("General");
  await user.keyboard("{Control>}{Shift>}k{/Shift}{/Control}");
  const find = screen.getByRole("combobox", { name: "Find an action" });
  await user.type(find, "forest{Enter}");
  await waitFor(() => expect(core.settings["appearance.theme"]).toBe("forest"));
  await user.keyboard("{Control>}{Shift>}k{/Shift}{/Control}");
  await user.type(screen.getByRole("combobox", { name: "Find an action" }), "hide folder names");
  expect(within(screen.getByRole("listbox", { name: "Actions" })).getAllByRole("option").map((each) => each.textContent)).toEqual(["Hide folder names in logs…"]);
  await user.keyboard("{Enter}");
  await screen.findByRole("switch", { name: "Hide folder names in logs", checked: true });
});

test("sets of shortcuts are whole, and own keys win over those of newer actions", async () => {
  for (const { value } of KEY_SETS) {
    const keys = readKeys(value);
    expect(writeKeys(keys)).toBe(value);
    expect(Object.values(keys)).not.toContain("");
  }
  // Ctrl+R came later for scanning. Who had it for something else keeps it.
  const own = readKeys("names:ctrl+r");
  expect(own).toMatchObject({ names: "ctrl+r", scan: "" });
  expect(writeKeys(own)).toBe("names:ctrl+r");
  const { core, user } = await open("Shortcuts");
  await user.selectOptions(screen.getByRole("combobox", { name: "Set of shortcuts" }), "Like VS Code");
  expect(core.settings["shortcuts.keys"]).toContain("search:ctrl+p");
});

test("a tab in code is as wide as was chosen", () => {
  const items = [{ id: 1, place: { number: 1 }, text: [{ text: "\tx", hit: false }] }] as unknown as Parameters<typeof codeOf>[0];
  expect([codeOf(items, 2).longest, codeOf(items, 8).longest]).toEqual([3, 9]);
});

test("one click on a name opens the file, and elsewhere on the line it selects", async () => {
  const { core, user } = await open("General");
  await user.click(screen.getByRole("radio", { name: "One click on its name" }));
  await user.keyboard("{Control>}2{/Control}");
  const row = (await screen.findAllByRole("row"))[1] as HTMLElement;
  const [name, folder] = within(row).getAllByRole("gridcell") as [HTMLElement, HTMLElement];
  await user.click(folder);
  expect(row.getAttribute("aria-selected")).toBe("true");
  expect(core.asked).toEqual([]);
  await user.click(name.querySelector(".name-link") as Element);
  expect(core.asked).toHaveLength(1);
});

test("the keys from outside lead to the search box", async () => {
  await open("General");
  window.dispatchEvent(new Event("neofile-search"));
  await screen.findByRole("grid");
  await waitFor(() => expect(document.activeElement?.getAttribute("type") ?? document.activeElement?.tagName).toMatch(/search|text|INPUT/));
});

test("keys that another program has are refused, and the setting stays as it was", async () => {
  const { core, user } = await open("General");
  core.setSetting = () => Promise.reject({ code: "UNAVAILABLE", message: "Another program uses these keys already. Choose others." });
  const box = screen.getByRole("combobox", { name: "Open the search from any program" });
  await user.selectOptions(box, "Ctrl+Alt+N");
  await screen.findByText(/Another program uses these keys already/);
  expect(box).toHaveProperty("value", "off");
});

test("hours without notifications are switched on and changed", async () => {
  const { core, user } = await open("Notifications");
  await user.click(screen.getByRole("switch", { name: "No notifications at these hours" }));
  await waitFor(() => expect(core.settings["notify.quiet"]).toBe("22:00-07:00"));
  fireEvent.change(screen.getByLabelText("No notifications until"), { target: { value: "06:30" } });
  await waitFor(() => expect(core.settings["notify.quiet"]).toBe("22:00-06:30"));
  await expectAccessible();
});

test("the columns of the list are ticked in Settings", async () => {
  const { core, user } = await open("Files and previews");
  await expectAccessible();
  await user.click(screen.getByRole("checkbox", { name: "Type" }));
  await waitFor(() => expect(core.settings["files.columns"]).toBe("folder type size modified"));
  await user.click(screen.getByRole("checkbox", { name: "Type" }));
  await waitFor(() => expect(core.settings["files.columns"]).toBe("usual"));
});

test("a copy of the settings brings them back, after showing what changes", async () => {
  const { core, user } = await open("Privacy and data");
  await user.click(button("Show copies of the settings"));
  await user.click(button("Make a copy now"));
  await waitFor(() => expect(core.backups).toHaveLength(1));
  core.settings["appearance.density"] = "roomy";
  await user.click(await screen.findByRole("button", { name: /^Go back to / }));
  await screen.findByText("Go back to these settings?");
  await expectAccessible();
  await user.click(button("Go back"));
  await waitFor(() => expect(core.settings["appearance.density"]).toBe("comfortable"));
});

test("settings are changed as text, and a mistake in it is told", async () => {
  const { core, user } = await open("Privacy and data");
  await user.click(button("Edit settings as text"));
  const box = screen.getByLabelText<HTMLTextAreaElement>("Settings as text");
  await waitFor(() => expect(box.value).toContain("appearance.density"));
  await expectAccessible();
  const good = box.value.replace('"appearance.density": "comfortable"', '"appearance.density": "compact"');
  fireEvent.change(box, { target: { value: "{" } });
  await user.click(button("Show changes…"));
  await screen.findByText("This text does not hold settings.");
  fireEvent.change(box, { target: { value: good } });
  await user.click(button("Show changes…"));
  await user.click(await screen.findByRole("button", { name: "Use them" }));
  await waitFor(() => expect(core.settings["appearance.density"]).toBe("compact"));
});
