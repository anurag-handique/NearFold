import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { StrictMode } from "react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { App } from "../src/app/App";
import { Store } from "../src/app/store";
import { addTab, closeTab, fitting, pick, type Places } from "../src/app/use-searches";
import type { FileRow } from "../src/bridge/types";
import { findAlerts } from "../src/features/activity/find-alerts";
import { NEW_SEARCH, toSaved } from "../src/features/files/query";
import { columnsSetting, columnsText, groupName, nextLine, readSorts, readWidths, shownColumns, toLines, withRecent, writeSorts, writeWidths } from "../src/features/files/view";
import { SampleCore, allSettings } from "./sample-core";

const DOCUMENTS = "D:\\Documents";

async function open(settings: Record<string, string> = {}, prepare?: (core: SampleCore) => void) {
  const core = new SampleCore({ folders: [DOCUMENTS, "E:\\Backup"], settings: allSettings({ "scan.onOpen": "off", ...settings }) });
  prepare?.(core);
  const user = userEvent.setup();
  render(
    <StrictMode>
      <App store={new Store(core)} />
    </StrictMode>,
  );
  await waitFor(() => expect(screen.queryByText("Opening the index")).toBeNull());
  return { core, user };
}

async function openFiles(settings: Record<string, string> = {}, prepare?: (core: SampleCore) => void) {
  const opened = await open(settings, prepare);
  await opened.user.keyboard("{Control>}2{/Control}");
  await screen.findAllByRole("grid", { name: "Files" });
  return opened;
}

const grid = () => screen.getByRole("grid", { name: "Files" });
const lists = () => screen.getAllByRole("grid", { name: "Files" });
const headings = () => within(grid()).getAllByRole("columnheader").map((each) => each.textContent);
const searchBox = () => screen.getByLabelText<HTMLInputElement>("Search files by name or folder");
const tabs = () => within(screen.getByRole("navigation", { name: "Open searches" })).getAllByRole("button").map((each) => each.textContent).filter(Boolean);

async function expectAccessible() {
  const { violations } = await axe.run(document.body, { rules: { "color-contrast": { enabled: false }, region: { enabled: false } } });
  expect(violations.map(({ id, nodes }) => `${id}: ${nodes[0]?.html}`)).toEqual([]);
}

beforeEach(() => {
  // The test page has no pictures of its own.
  vi.stubGlobal("createImageBitmap", async () => ({ width: 30, height: 20 }));
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

test("columns, widths and orders are read and written as the core keeps them", () => {
  expect(shownColumns("usual")).toEqual(["folder", "size", "modified"]);
  expect(shownColumns("size type -folder -modified")).toEqual(["size", "type"]);
  for (const value of ["usual", "folder type size modified", "size -folder type modified"]) expect(columnsSetting(columnsText(value))).toBe(value);
  // `Arrange` says "usual" when everything is ticked, which is not how the list is at first.
  expect(columnsSetting("usual")).toBe("folder type size modified");
  expect(readWidths("folder:300 size:90")).toEqual({ folder: 300, size: 90 });
  expect(readWidths("auto")).toEqual({});
  expect(writeWidths({ size: 90.4, folder: 300 })).toBe("folder:300 size:90");
  expect(writeWidths({})).toBe("auto");
  expect(writeSorts(readSorts("3:size:down 12:name:up"))).toBe("3:size:down 12:name:up");
  expect(writeSorts(new Map())).toBe("none");
  expect(withRecent(["a", "b"], "b")).toEqual(["b", "a"]);
  expect(withRecent(Array.from({ length: 20 }, (_, at) => String(at)), "new")).toHaveLength(20);
});

const file = (id: number, extension: string, modifiedMs: number | null) => ({ id, extension, modifiedMs, displayFolder: "D:\\A" }) as FileRow;

test("dates are in the same groups as in the core", () => {
  const now = new Date(2027, 5, 20, 12);
  const at = (...date: [number, number, number, number?]) => groupName(file(1, "pdf", new Date(...date).getTime()), "date", now);
  expect([at(2027, 5, 20), at(2027, 5, 19, 23), at(2027, 5, 14), at(2027, 5, 13, 23), at(2027, 4, 22), at(2027, 4, 21, 23), at(2027, 0, 1), at(2026, 11, 31, 23)]).toEqual([
    "Today", "Yesterday", "Past 7 days", "Past 30 days", "Past 30 days", "Earlier this year", "Earlier this year", "Older",
  ]);
  expect(groupName(file(1, "pdf", null), "date", now)).toBe("No date");
});

test("lines of pictures end with their group, and the keys go up and down in them", () => {
  const rows = [file(1, "jpg", 0), file(2, "jpg", 0), file(3, "jpg", 0), file(4, "jpg", 0), file(5, "pdf", 0), file(6, "pdf", 0)];
  const lines = toLines(rows, "type", 3);
  expect(lines.map((line) => ("heading" in line ? line.heading : line.files.map(({ id }) => id)))).toEqual(["Image", [1, 2, 3], [4], "PDF document", [5, 6]]);
  expect(nextLine(lines, 2, 1)).toBe(3);
  expect(nextLine(lines, 3, 1)).toBe(4);
  expect(nextLine(lines, 5, -1)).toBe(3);
  expect(nextLine(lines, 5, 1)).toBe(5);
  expect(toLines(rows, "none", 1)).toHaveLength(6);
});

test("the chosen columns are shown, and an edge moves with the keyboard", async () => {
  const { core, user } = await openFiles({ "files.columns": "size type -folder -modified" });
  expect(headings()).toEqual(["Name", "Size", "Type"]);
  screen.getByRole("separator", { name: "Width of Type" }).focus();
  await user.keyboard("{ArrowLeft}");
  await waitFor(() => expect(core.settings["files.columnWidths"]).toMatch(/^type:\d+$/));
  await user.dblClick(screen.getByRole("separator", { name: "Width of Type" }));
  await waitFor(() => expect(core.settings["files.columnWidths"]).toBe("auto"));
  await expectAccessible();
});

test("files are grouped under headings, which the keys pass over", async () => {
  const { user } = await openFiles();
  await user.click(screen.getByRole("button", { name: "View" }));
  await user.click(screen.getByRole("menuitemradio", { name: "Group by type" }));
  await waitFor(() => expect(grid().querySelectorAll(".table-group").length).toBeGreaterThan(0));
  grid().focus();
  await user.keyboard("{ArrowDown}{ArrowDown}");
  const chosen = grid().querySelector('[aria-selected="true"]');
  expect(grid().getAttribute("aria-activedescendant")).toBe(chosen?.id);
  await expectAccessible();
});

test("files are shown as pictures, and only photos and PDFs are asked for", async () => {
  const { core, user } = await openFiles({ "files.view": "grid", "files.pictureSize": "small" }, (each) => {
    for (const { id } of each.files) each.pictures.set(id, new Uint8Array([1, 2, 3]));
  });
  await waitFor(() => expect(within(grid()).getAllByRole("img").length).toBeGreaterThan(0));
  const asked = core.picturesAsked.map(([id]) => core.files.find((each) => each.id === id)?.extension);
  expect(asked.every((extension) => ["jpg", "jpeg", "png", "pdf"].includes(extension ?? ""))).toBe(true);
  expect(core.picturesAsked.some(([, side]) => side === 160)).toBe(true);
  grid().focus();
  await user.keyboard("{ArrowRight}");
  expect(within(grid()).getAllByRole("gridcell", { selected: true })).toHaveLength(1);
  await expectAccessible();
});

test("without pictures in Settings, the details ask for none", async () => {
  const { core } = await openFiles({ "preview.pictures": "off" });
  await new Promise((done) => setTimeout(done, 300));
  expect(core.picturesAsked).toEqual([]);
});

test("the right-click menu has the chosen actions in their order", async () => {
  await openFiles({ "files.menu": "copy open -reveal -groups -details" });
  fireEvent.contextMenu(grid().querySelector("[aria-selected]")!);
  expect(screen.getAllByRole("menuitem").map((each) => each.textContent)).toEqual([expect.stringContaining("Copy path"), expect.stringContaining("Open")]);
});

test("the search waits for Enter when the person wants that", async () => {
  const { core, user } = await openFiles({ "search.instant": "enter", "search.matchCase": "on", "search.wholeWords": "on", "search.pageSize": "50" });
  const asked = vi.spyOn(core, "searchFiles");
  await user.type(searchBox(), "invoice");
  expect(asked.mock.calls.some(([query]) => query.text !== "")).toBe(false);
  await user.keyboard("{Enter}");
  await waitFor(() => expect(asked).toHaveBeenLastCalledWith(expect.objectContaining({ text: "invoice", matchCase: true, wholeWords: true, limit: 50 })));
  await user.click(screen.getByRole("button", { name: "Clear the search" }));
  await waitFor(() => expect(asked).toHaveBeenLastCalledWith(expect.objectContaining({ text: "" })));
});

test("earlier searches are offered under the empty box, and forgotten when that is switched off", async () => {
  const { core, user } = await openFiles({ "search.history": "on" });
  await user.type(searchBox(), "invoice{Enter}");
  await waitFor(() => expect(core.settings["search.recentList"]).toBe('["invoice"]'));
  await user.clear(searchBox());
  await user.click(searchBox());
  await user.keyboard("{ArrowDown}");
  expect(screen.getByRole("option", { name: "invoice", selected: true })).toBeTruthy();
  await expectAccessible();
  await user.keyboard("{Enter}");
  expect(searchBox().value).toBe("invoice");
  const store = new Store(core);
  await store.load();
  await store.setSetting("search.history", "off");
  expect(store.settingValue("search.recentList")).toBe("none");
});

test("nothing that was searched for is stored unless the person wants it", async () => {
  const { core, user } = await openFiles();
  await user.type(searchBox(), "invoice{Enter}");
  await new Promise((done) => setTimeout(done, 700));
  expect([core.settings["search.recentList"], core.settings["search.lastFilters"], core.settings["files.openTabs"]]).toEqual(["none", "none", "none"]);
});

test("the filters are there again at the next start, without the words", async () => {
  const filters = JSON.stringify(toSaved({ ...NEW_SEARCH, text: "secret", type: "pdf", rootId: 999 }));
  const { core, user } = await openFiles({ "search.keepFilters": "on", "search.lastFilters": filters });
  expect(searchBox().value).toBe("");
  expect(screen.getByRole("button", { name: "Clear type filter" })).toBeTruthy();
  await user.type(searchBox(), "x");
  await waitFor(() => expect(JSON.parse(core.settings["search.lastFilters"]!)).toMatchObject({ text: "", type: "pdf", rootId: null }), { timeout: 2000 });
});

test("each folder keeps its own order", async () => {
  const { core, user } = await openFiles({ "files.sortByFolder": "on" });
  const [first, second] = core.roots;
  const choose = async (menu: string, item: string) => {
    await user.click(screen.getByRole("button", { name: new RegExp(`^${menu}:`) }));
    await user.click(screen.getByRole("menuitemradio", { name: item }));
  };
  await choose("Folder", first!.displayPath);
  await user.click(within(grid()).getByRole("button", { name: "Size" }));
  await waitFor(() => expect(core.settings["files.folderSorts"]).toBe(`${first!.id}:size:down`));
  await choose("Folder", second!.displayPath);
  expect(within(grid()).getByRole("columnheader", { name: /Size/ }).getAttribute("aria-sort")).toBeNull();
  await choose("Folder", first!.displayPath);
  await waitFor(() => expect(within(grid()).getByRole("columnheader", { name: /Size/ }).getAttribute("aria-sort")).toBe("descending"));
});

test("tabs open, change and close with the keyboard, and are kept", async () => {
  const { core, user } = await openFiles({ "files.tabs": "keep" });
  expect(tabs()).toEqual(["All files"]);
  await user.type(searchBox(), "invoice");
  await user.keyboard("{Control>}t{/Control}");
  expect(searchBox().value).toBe("");
  await user.keyboard("notes");
  expect(tabs()).toEqual(["invoice", "notes"]);
  await expectAccessible();
  await user.keyboard("{Control>}{Tab}{/Control}");
  expect(searchBox().value).toBe("invoice");
  await waitFor(() => expect((JSON.parse(core.settings["files.openTabs"]!) as { text: string }[]).map(({ text }) => text)).toEqual(["invoice", "notes"]), { timeout: 2000 });
  await user.keyboard("{Control>}w{/Control}");
  expect(tabs()).toEqual(["notes"]);
  await user.keyboard("{Control>}w{/Control}");
  expect(tabs()).toEqual(["All files"]);
});

test("tabs are there again at the next start", async () => {
  const saved = JSON.stringify([toSaved({ ...NEW_SEARCH, text: "lease" }), toSaved({ ...NEW_SEARCH, type: "pdf" })]);
  await open({ "files.tabs": "keep", "files.openTabs": saved });
  await userEvent.keyboard("{Control>}2{/Control}");
  await waitFor(() => expect(tabs()[0]).toBe("lease"));
  expect(tabs()).toHaveLength(2);
});

test("two lists have their own search, and the box is about the one in use", async () => {
  const { user } = await openFiles({ "files.split": "on" });
  expect(lists()).toHaveLength(2);
  await user.type(searchBox(), "invoice");
  await waitFor(() => expect(lists()[0]!.textContent).not.toBe(lists()[1]!.textContent));
  await user.click(lists()[1]!.querySelector("[aria-selected]")!);
  expect(searchBox().value).toBe("");
  const ids = [...document.querySelectorAll("[id]")].map(({ id }) => id);
  expect(new Set(ids).size).toBe(ids.length);
  await expectAccessible();
});

test("places keep what the person looks at when tabs or the second list go", () => {
  const start: Places = { tabs: [{ id: 1, search: NEW_SEARCH }], left: 1, right: null, active: "left" };
  expect(fitting(start, false, false)).toBe(start);
  const two = fitting(start, true, true);
  expect(two).toMatchObject({ left: 1, right: 2 });
  const inRight = pick(two, 2);
  expect(fitting(inRight, false, false)).toMatchObject({ tabs: [{ id: 2 }], left: 2, right: null, active: "left" });
  const three = addTab(inRight);
  expect(three).toMatchObject({ left: 1, right: 3, active: "right" });
  expect(pick(three, 1).active).toBe("left");
  expect(closeTab(three, 3)).toMatchObject({ left: 1, right: 2 });
  // Two lists need two searches.
  expect(closeTab(two, 2).tabs).toHaveLength(2);
  let full = start;
  for (let more = 0; more < 20; more += 1) full = addTab(full);
  expect(full.tabs).toHaveLength(12);
});

test("the text of a document waits for Space, and a large file for a click", async () => {
  const { user } = await openFiles({ "preview.text": "ask", "preview.textSize": "130" }, (core) => core.write(core.files[0]!.name, "The lease ends in May."));
  await screen.findByRole("button", { name: "Show the text" });
  expect(screen.queryByText("The lease ends in May.")).toBeNull();
  grid().focus();
  await user.keyboard(" ");
  const text = await screen.findByText("The lease ends in May.");
  expect(text.closest<HTMLElement>(".preview-text")?.style.getPropertyValue("--preview-size")).toBe("1.3");
  await user.keyboard(" ");
  expect(screen.queryByText("The lease ends in May.")).toBeNull();
});

test("no preview for a file over the limit, until it is asked for", async () => {
  const { core, user } = await openFiles({ "preview.most": "1" }, (each) => {
    each.files[0]!.size = 5_000_000;
    each.write(each.files[0]!.name, "The lease ends in May.");
  });
  const shown = await screen.findByText(/Larger than 1 MB/);
  expect(core.picturesAsked).toEqual([]);
  await user.click(within(shown).getByRole("button", { name: "Show it" }));
  expect(await screen.findByText("The lease ends in May.")).toBeTruthy();
});

test("the window is blurred while another one is in front, only if wanted", async () => {
  const page = document.documentElement;
  await open();
  fireEvent.blur(window);
  expect(page.dataset["away"]).toBeUndefined();
  cleanup();
  await open({ "privacy.blurAway": "on" });
  fireEvent.blur(window);
  expect(page.dataset["away"]).toBe("");
  fireEvent.focus(window);
  expect(page.dataset["away"]).toBeUndefined();
});

test("an index over the limit is an alert", async () => {
  expect(findAlerts([], [], { bytes: 5, limit: 5 })).toEqual([]);
  const { user } = await open({ "performance.indexLimit": "500" }, (core) => {
    const before = core.getPrivacyStatus;
    core.getPrivacyStatus = async () => ({ ...(await before()), indexBytes: 800 * 1024 * 1024 });
  });
  await user.keyboard("{Control>}4{/Control}");
  await user.click(await screen.findByRole("radio", { name: "Alerts (1)" }));
  expect(await screen.findByText(/The index takes 800/)).toBeTruthy();
});
