import { fireEvent, act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { StrictMode } from "react";
import { afterEach, expect, test } from "vitest";
import tauriConfig from "../../src-tauri/tauri.conf.json";
import page from "../index.html?raw";
import { App } from "../src/app/App";
import { keyNames, readKeys, writeKeys } from "../src/app/shortcuts";
import { Store } from "../src/app/store";
import { TITLE_BAR_SLOT } from "../src/app/TitleBar";
import { firstRun } from "../src/features/onboarding/Onboarding";
import { onlyLetters } from "../src/shared/tags";
import { PRODUCT_NAME } from "../src/shared/product";
import { SampleCore, allSettings, fail } from "./sample-core";

const DOCUMENTS = "D:\\Documents";
const DOWNLOADS = "C:\\Users\\Asha\\Downloads";
const quiet = allSettings({ "scan.onOpen": "off" });

async function open(core: SampleCore) {
  const user = userEvent.setup();
  render(
    <StrictMode>
      <App store={new Store(core)} />
    </StrictMode>,
  );
  await waitFor(() => expect(screen.queryByText("Opening the index")).toBeNull());
  return user;
}

const button = (name: string | RegExp) => screen.getByRole("button", { name });
const rail = () => within(screen.getByRole("navigation", { name: "Screens" }));
const rows = () => within(screen.getByRole("grid")).getAllByRole("row").slice(1);

async function expectAccessible() {
  // Colour needs real layout, so contrast is checked in a browser.
  const { violations } = await axe.run(document.body, {
    rules: { "color-contrast": { enabled: false }, region: { enabled: false } },
  });
  expect(violations.map(({ id, nodes }) => `${id}: ${nodes[0]?.html}`)).toEqual([]);
}

test("the name is the same in the interface, the page title and the app config", () => {
  expect(PRODUCT_NAME).toBe(tauriConfig.productName);
  expect(page).toContain(`<title>${PRODUCT_NAME}</title>`);
});

// The folder choice in the first run is hidden for now. Its tests bring it back for themselves.
afterEach(() => {
  firstRun.folders = false;
});

/** From Welcome, through the three steps, to the choice of folders. Nothing moves here, so nothing has to be waited for. */
async function toFolders(user: Awaited<ReturnType<typeof open>>) {
  firstRun.folders = true;
  await user.click(button("Get started"));
  await user.click(button("Continue"));
  await user.click(button("Continue"));
  await user.click(button("Choose folders"));
}

test("Welcome shows only features that this build has", async () => {
  await open(new SampleCore());
  expect(screen.queryByText(/Ask your documents/)).toBeNull();
  cleanup();
  const core = new SampleCore();
  core.documents = new Map();
  core.giveAi();
  await open(core);
  // Ask and Summarise. Organise needs the organiser as well.
  for (const words of [/Ask your documents/, /Long documents/]) screen.getByText(words);
  expect(screen.queryByText(/Describe the order/)).toBeNull();
});

test("the three steps tell about AI only when this build has it, and the start page always does", async () => {
  for (const has of [true, false]) {
    const core = new SampleCore();
    core.documents = new Map();
    if (has) core.giveAi();
    const user = await open(core);
    await user.click(button("Get started"));
    screen.getByRole("heading", { name: has ? "Search, or just ask" : "Find what you need" });
    cleanup();
    core.settings["general.welcomeDone"] = "on";
    await open(core);
    await screen.findByRole("heading", { name: "Choose the folders to search" });
    screen.getByText("AI assistant");
    cleanup();
  }
});

test("a new person gets from Welcome to the Overview, and adds the first folder there", async () => {
  const core = new SampleCore();
  const user = await open(core);
  await user.click(button("Get started"));
  await user.click(button("Continue"));
  await user.click(button("Continue"));
  await user.click(button("Continue"));
  await screen.findByRole("heading", { name: "Choose the folders to search" });
  expect(core.settings["general.welcomeDone"]).toBe("on");
  expect(core.jobs).toHaveLength(0);
  await expectAccessible();
  await user.click(button("Add folders"));
  await screen.findByText(/^Everything is up to date\./, {}, { timeout: 4000 });
  expect(core.jobs.map((job) => job.state)).toEqual(["completed"]);
});

test("with the folder choice shown, a new person gets from Welcome to a finished scan of every folder", async () => {
  firstRun.folders = true;
  const core = new SampleCore();
  const user = await open(core);
  screen.getByRole("heading", { name: "Welcome to Neofile" });
  await expectAccessible();
  await user.click(button("Get started"));
  screen.getByRole("heading", { name: "Ready in three steps" });
  await expectAccessible();
  await user.click(button("Continue"));
  await user.click(button("Continue"));
  await user.click(button("Choose folders"));
  // Going back shows the last step, and forward again is one click.
  await user.click(button("Back"));
  await user.click(button("Choose folders"));
  expect(button("Start")).toHaveProperty("disabled", true);
  await user.click(button("Add folders"));
  await user.click(button("Add folders"));
  await screen.findByText(DOWNLOADS);
  await expectAccessible();
  await user.click(button("Start"));
  screen.getByRole("heading", { name: "Building your index" });
  button("Pause");
  await expectAccessible();
  expect(core.settings["general.welcomeDone"]).toBe("on");
  await screen.findByRole("heading", { name: "Your index is ready" }, { timeout: 4000 });
  expect(core.jobs.map((job) => job.state)).toEqual(["completed", "completed"]);
  await user.click(button("Go to Overview"));
  await screen.findByText(/^Everything is up to date\./);
  // Finishing the welcome does not scan the same folders again.
  expect(core.jobs).toHaveLength(2);
});

test("the first page tells the version, and what privacy and the licence mean", async () => {
  const user = await open(new SampleCore());
  await screen.findByText("Version 0.1.0");
  await user.click(button("Privacy"));
  const notice = within(await screen.findByRole("dialog", { name: "Privacy in Neofile" }));
  notice.getByText(/never sent from this PC/);
  notice.getByText(/It is not encrypted/);
  await expectAccessible();
  await user.click(notice.getByRole("button", { name: "Close" }));
  await user.click(button("Licence"));
  within(await screen.findByRole("dialog", { name: "Licence" })).getByText(/MIT licence or the Apache License 2\.0/);
  await expectAccessible();
  await user.click(button("Show the licences of parts by others"));
  await screen.findByRole("textbox", { name: "Licences" });
  await user.click(button("Close"));
  screen.getByRole("heading", { name: "Welcome to Neofile" });
});

test("reading the text of scanned files does not count them twice", async () => {
  const core = new SampleCore({ files: 40 });
  core.documents = new Map([[1, ["Text."]]]);
  const user = await open(core);
  await toFolders(user);
  await user.click(button("Add folders"));
  await screen.findByText(DOCUMENTS);
  await user.click(button("Start"));
  await core.readDocuments();
  await screen.findByRole("heading", { name: "Your index is ready" }, { timeout: 4000 });
  expect(core.jobs[0]).toMatchObject({ kind: "texts", state: "completed", filesSeen: 1 });
  screen.getByText("40 files checked");
});

test("a hundred folders are a list with the button to add more above it", async () => {
  const core = new SampleCore();
  core.picks = [Array.from({ length: 100 }, (_, n) => `D:\\Projects\\Client ${n + 1}`), DOCUMENTS];
  const user = await open(core);
  await toFolders(user);
  await user.click(button("Add folders"));
  await screen.findByText("100 folders");
  expect(screen.getAllByRole("button", { name: /^Remove D:/ })).toHaveLength(100);
  await expectAccessible();
  await user.click(button("Add folders"));
  await screen.findByText("101 folders");
});

test("a refused folder is explained where it was chosen", async () => {
  const core = new SampleCore();
  core.picks = [DOCUMENTS, DOCUMENTS, null];
  const user = await open(core);
  await toFolders(user);
  await user.click(button("Add folders"));
  await user.click(button("Add folders"));
  expect((await screen.findByRole("alert")).textContent).toContain("already covered");
  await user.click(button("Add folders"));
  await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
  expect(core.roots).toHaveLength(1);
});

test("several folders are added in one go, and a refused one does not stop the others", async () => {
  const core = new SampleCore();
  core.picks = [[DOCUMENTS, DOWNLOADS], ["D:\\Photos", DOCUMENTS]];
  const user = await open(core);
  await toFolders(user);
  await user.click(button("Add folders"));
  await screen.findByText(DOWNLOADS);
  await user.click(button("Add folders"));
  expect((await screen.findByRole("alert")).textContent).toContain("Documents was not added. That folder is already covered");
  expect(core.roots.map((root) => root.displayPath)).toEqual([DOCUMENTS, DOWNLOADS, "D:\\Photos"]);
});

test("folders added later from the Overview are all scanned", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  core.picks = [[DOWNLOADS, "D:\\Photos"]];
  const user = await open(core);
  await user.click(button("Add folders"));
  await waitFor(() => expect(core.roots).toHaveLength(3));
  const added = core.roots.slice(1).map((root) => root.id);
  await waitFor(() => expect(added.every((id) => core.jobs.some((job) => job.kind === "scan" && job.rootId === id))).toBe(true));
});

test("Welcome is not shown again, and only screens that work are listed", async () => {
  await open(new SampleCore({ folders: [DOCUMENTS], settings: quiet }));
  const names = rail().getAllByRole("button").map((each) => each.textContent);
  expect(names).toEqual(["Overview", "Files", "Storage", "Activity", "Privacy", "Collections", "Knowledge", "Settings"]);
});

test("every screen passes the accessibility checks", async () => {
  const user = await open(new SampleCore({ folders: [DOCUMENTS, DOWNLOADS], settings: quiet }));
  for (const name of ["Overview", "Files", "Storage", "Activity", "Privacy", "Collections", "Knowledge", "Settings"]) {
    await user.click(rail().getByRole("button", { name }));
    if (name === "Files") await screen.findByRole("grid");
    await expectAccessible();
  }
  for (const name of ["Appearance", "Search", "Folders and scans", "Privacy and data", "Shortcuts", "About"]) {
    await user.click(within(screen.getByRole("navigation", { name: "Settings sections" })).getByRole("button", { name }));
    await expectAccessible();
  }
});

test("a file is found, opened and shown with the keyboard alone", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  const user = await open(core);
  await user.keyboard("{Control>}k{/Control}setup-tool");
  await waitFor(() => expect(rows().map((row) => row.textContent)[0]).toContain("setup-tool"));
  await waitFor(() => expect(rows().every((row) => row.textContent?.includes("setup-tool"))).toBe(true));
  await user.keyboard("{Control>}a{/Control}Invoice-tracker");
  await waitFor(() => expect(rows()[0]?.textContent).toContain("Invoice-tracker.xlsx"));
  await user.keyboard("{ArrowDown}{Enter}{ArrowDown}{Control>}{Enter}{/Control}");
  expect(core.asked).toEqual(["open Invoice-tracker.xlsx", "reveal Invoice-tracker-1.xlsx"]);
  await user.keyboard("{Escape}");
  expect(screen.getByRole("textbox")).toHaveProperty("value", "");
});

test("a program is shown in its folder, never opened", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  const user = await open(core);
  await user.keyboard("{Control>}k{/Control}setup-tool.exe");
  await waitFor(() => expect(rows()).toHaveLength(1));
  await user.dblClick(rows()[0] as HTMLElement);
  await screen.findByText("This type of file is shown in its folder, not opened.");
  expect(core.asked).toEqual(["reveal setup-tool.exe"]);
  await waitFor(() => expect(screen.queryByRole("button", { name: "Open" })).toBeNull());
});

test("filters combine with the text and can be cleared", async () => {
  const user = await open(new SampleCore({ folders: [DOCUMENTS, DOWNLOADS], settings: quiet }));
  await user.keyboard("{Control>}k{/Control}invoice");
  await screen.findByRole("grid");
  await user.click(button("Type: Any type"));
  await expectAccessible();
  await user.click(screen.getByRole("menuitemradio", { name: "Spreadsheets" }));
  await user.click(button("Folder: All folders"));
  await user.click(screen.getByRole("menuitemradio", { name: DOWNLOADS }));
  await waitFor(() => {
    const text = rows().map((row) => row.textContent);
    expect(text.length).toBeGreaterThan(0);
    expect(text.every((row) => row?.includes(".xlsx") && row.includes("Downloads"))).toBe(true);
  });
  await user.click(screen.getByRole("textbox"));
  await user.keyboard("zzz");
  await user.click(await screen.findByRole("button", { name: "Clear filters" }));
  button("Type: Any type");
  button("Folder: All folders");
});

test("a long list keeps loading at its end while a scan changes the index", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], files: 4000, speed: 500, settings: allSettings() });
  const search = core.searchFiles;
  core.searchFiles = async (query) => {
    await new Promise((done) => setTimeout(done, 300));
    return search(query);
  };
  await open(core);
  await userEvent.keyboard("{Control>}2{/Control}");
  const table = await screen.findByRole("grid");
  // Holds the list at its end, as dragging the scroll bar to the bottom does.
  const hold = setInterval(() => {
    const end = (table.lastElementChild as HTMLElement).style.height;
    table.scrollTop = Number.parseInt(end, 10);
    table.dispatchEvent(new Event("scroll"));
  }, 1);
  try {
    await waitFor(() => expect(screen.getByText("4,000 files")).toBeTruthy(), { timeout: 8000 });
  } finally {
    clearInterval(hold);
  }
  // Back to the top. At its end, the new list would load its next page before the first can be seen.
  table.scrollTop = 0;
  table.dispatchEvent(new Event("scroll"));
  // Files were added while the list was open. It keeps its place until asked, then starts afresh.
  await userEvent.click(await screen.findByRole("button", { name: "Update list" }));
  await waitFor(() => expect(screen.getByText("First 100 files")).toBeTruthy());
  await waitFor(() => expect(screen.queryByRole("button", { name: "Update list" })).toBeNull());
});

test("Update list still works when the index changes before the new list arrives", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], files: 4000, settings: quiet });
  const store = new Store(core);
  render(<App store={store} />);
  await waitFor(() => expect(screen.queryByText("Opening the index")).toBeNull());
  await userEvent.keyboard("{Control>}2{/Control}");
  const table = await screen.findByRole("grid");
  const search = core.searchFiles;
  await waitFor(() => {
    table.scrollTop = Number.parseInt((table.lastElementChild as HTMLElement).style.height, 10);
    table.dispatchEvent(new Event("scroll"));
    expect(screen.getByText("First 600 files")).toBeTruthy();
  });
  table.scrollTop = 0;
  table.dispatchEvent(new Event("scroll"));
  await act(() => store.load());
  const update = await screen.findByRole("button", { name: "Update list" });

  let answers = 0;
  core.searchFiles = async (query) => {
    await new Promise((done) => setTimeout(done, 200));
    answers += 1;
    return search(query);
  };
  await userEvent.click(update);
  await new Promise((done) => setTimeout(done, 100));
  expect(answers).toBe(0);
  await act(() => store.load());
  await waitFor(() => expect(screen.getByText("First 100 files")).toBeTruthy());
  expect(screen.queryByRole("button", { name: "Update list" })).toBeNull();
});

test("late answers to an older search are dropped", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  const search = core.searchFiles;
  core.searchFiles = async (query) => {
    const answer = await search(query);
    if (query.text === "notes") await new Promise((done) => setTimeout(done, 250));
    return answer;
  };
  const user = await open(core);
  await user.keyboard("{Control>}k{/Control}notes");
  await new Promise((done) => setTimeout(done, 100));
  await user.keyboard("{Control>}a{/Control}gradle");
  await waitFor(() => expect(rows()[0]?.textContent).toContain("gradle"));
  await new Promise((done) => setTimeout(done, 300));
  expect(rows().every((row) => row.textContent?.includes("gradle"))).toBe(true);
});

test("a scan can be paused, resumed and cancelled, and cancelling stops the ones waiting", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS, DOWNLOADS], scanned: false, settings: quiet, speed: 1 });
  const user = await open(core);
  await user.click(button("Scan now"));
  await user.click(await screen.findByRole("button", { name: "Pause" }));
  expect(core.jobs.at(-1)?.state).toBe("paused");
  await screen.findByText(/^Paused while scanning/);
  await user.keyboard("{Control>}{Shift>}p{/Shift}{/Control}");
  await waitFor(() => expect(core.jobs.at(-1)?.state).toBe("running"));
  screen.getByText(/1 more job waiting/);
  await user.click(button("Cancel all"));
  await screen.findByText(/have not been scanned/);
  await new Promise((done) => setTimeout(done, 700));
  expect(core.jobs.map((job) => job.state)).toEqual(["cancelled", "cancelled"]);
  await user.click(button("2 folders"));
  expect(await screen.findAllByText("Scan not finished")).toHaveLength(2);
});

test("the menus of the title bar open when pointed at, and Actions has what can be started", async () => {
  const slot = document.body.appendChild(document.createElement("div"));
  slot.id = TITLE_BAR_SLOT;
  try {
    const core = new SampleCore({ folders: [DOCUMENTS], settings: { ...quiet, "assistant.on": "on" }, speed: 1 });
    core.giveAi("Gemma 4 E2B");
    core.organise = true;
    const user = await open(core);
    // The Overview does not repeat what the bar has, so there is one of each.
    button("Scan now");
    expect(screen.queryByRole("button", { name: "Add folders" })).toBeNull();
    const search = screen.getByPlaceholderText(/^Search files/);
    await user.click(search);
    await user.hover(button("Actions"));
    const actions = within(screen.getByRole("menu", { name: "Actions" }));
    for (const name of ["Add folders…", "Ask a question", "Summarise a folder", "Organise files", "Find copies"]) {
      actions.getByRole("menuitem", { name });
    }
    // Typing still goes to the search box.
    expect(document.activeElement).toBe(search);
    await user.hover(button("View"));
    screen.getByRole("menu", { name: "View" });
    await user.unhover(button("View"));
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
    await user.click(button("Actions"));
    await user.click(screen.getByRole("menuitem", { name: "Scan all folders now" }));
    await screen.findByText(/^Scanning Documents/, { selector: ".working" });
    await user.click(button("Pause"));
    await user.click(await screen.findByRole("button", { name: "Resume" }));
    await user.click(button("Actions"));
    await user.click(screen.getByRole("menuitem", { name: "Summarise a folder" }));
    await screen.findByRole("heading", { level: 1, name: "Ask" });
    // Every button at the end of the bar does what it says.
    // One button: each press gives the next size, and it says which one is there now.
    for (const [look, sidebar, width] of [["small, names below", "names", "192"], ["full, names beside", "icons", "192"], ["icons only", "names", "auto"]]) {
      await user.click(await screen.findByRole("button", { name: `Side menu: ${look}` }));
      await waitFor(() => expect([core.settings["appearance.sidebar"], core.settings["appearance.railWidth"]]).toEqual([sidebar, width]));
    }
    // Only Files has a details pane.
    expect(screen.queryByRole("button", { name: /details pane$/ })).toBeNull();
    await user.click(rail().getByRole("button", { name: "Files" }));
    await user.click(await screen.findByRole("button", { name: "Hide the details pane" }));
    await waitFor(() => expect(core.settings["appearance.detailsPane"]).toBe("off"));
    // Something to reset is only there once a width was changed.
    expect(screen.queryByRole("button", { name: "Reset panel widths" })).toBeNull();
    screen.getByRole("separator", { name: "Width of the navigation" }).focus();
    await user.keyboard("{End}");
    await user.click(await screen.findByRole("button", { name: "Reset panel widths" }));
    await waitFor(() => expect(core.settings["appearance.railWidth"]).toBe("auto"));
    expect(screen.queryByRole("button", { name: "Reset panel widths" })).toBeNull();
    await user.click(button("Switch to dark theme"));
    await user.click(await screen.findByRole("button", { name: "Switch to light theme" }));
    await user.click(button(/^Alerts/));
    await waitFor(() => expect((screen.getByRole("radio", { name: /^Alerts/ }) as HTMLInputElement).checked).toBe(true));
    await user.click(button("Open Settings"));
    await screen.findByRole("heading", { level: 1, name: "Settings" });
    await user.click(button("Quick actions"));
    // A press inside leaves it open, and one outside closes it.
    const list = await screen.findByRole("dialog");
    await user.click(screen.getByText("Go to"));
    screen.getByRole("dialog");
    await user.click(list);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  } finally {
    cleanup();
    slot.remove();
  }
});

test("Activity shows what runs and waits, and each job can be cancelled", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS, DOWNLOADS], settings: quiet, speed: 1 });
  const user = await open(core);
  await user.click(button("Scan now"));
  await user.keyboard("{Control>}3{/Control}");
  await user.click(screen.getByRole("radio", { name: "Duplicates" }));
  await user.click(await screen.findByRole("button", { name: "Find copies" }));
  await screen.findByText("Waiting to find copies");
  await user.click(rail().getByRole("button", { name: "Activity" }));
  const list = within(screen.getByRole("region", { name: "Running and waiting" }));
  expect(list.getAllByText("Waiting for the job before it")).toHaveLength(2);
  await expectAccessible();
  await user.click(list.getByRole("button", { name: `Cancel: Scan ${DOWNLOADS}` }));
  await waitFor(() => expect(list.getAllByText("Waiting for the job before it")).toHaveLength(1));
  await user.click(list.getByRole("button", { name: `Cancel: Scanning ${DOCUMENTS}` }));
  // The check for copies is next, by itself.
  await screen.findByRole("progressbar", { name: "Finding exact copies" }, { timeout: 3000 });
  await user.click(button("Change"));
  await user.click(await screen.findByRole("radio", { name: /^Eco/ }));
  expect(core.settings["performance.mode"]).toBe("eco");
  await expectAccessible();
});

test("work that waits for quiet hours says so, and can be let through", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet, speed: 1 });
  const user = await open(core);
  await user.click(button("Scan now"));
  Object.assign(core.jobs[0]!, { state: "paused", held: "quietHours" });
  await screen.findByText(/^Waiting until the quiet hours are over/, { selector: ".working" }, { timeout: 3000 });
  await expectAccessible();
  await user.click(button("Resume"));
  await screen.findByText(/^Scanning Documents/, { selector: ".working" });
});

test("what this PC has is shown, and what the system did not say is not guessed", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  const user = await open(core);
  const show = async () => {
    await user.keyboard("{Control>},{/Control}");
    await user.click(await screen.findByRole("button", { name: "Performance" }));
  };
  await show();
  await screen.findByText("Example Processor 9000, 6 cores, 12 threads");
  screen.getByText("Example Graphics 600, 128.0 MB of its own");
  screen.getByText("Example Graphics 4000, 4.0 GB of its own, switched off in Windows");
  await expectAccessible();
  core.hardware = {
    memory: null,
    memoryAvailable: null,
    processor: null,
    cores: null,
    threads: null,
    graphics: [],
    disk: 1024 ** 3,
    diskFree: 0,
  };
  await user.click(screen.getByRole("button", { name: "General" }));
  await show();
  expect(await screen.findAllByText("Not known")).toHaveLength(2);
  screen.getByText("None found");
  screen.getByText("1.0 GB, 0 bytes free");
});

test("memory for reading documents can be limited", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: { ...quiet, "performance.memoryLimit": "auto" } });
  const user = await open(core);
  await user.keyboard("{Control>},{/Control}");
  await user.click(await screen.findByRole("button", { name: "Performance" }));
  await user.selectOptions(screen.getByLabelText("Memory for reading documents"), "512 MB");
  expect(core.settings["performance.memoryLimit"]).toBe("512");
  await expectAccessible();
});

test("quiet hours are saved as whole times only", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  const user = await open(core);
  await user.keyboard("{Control>},{/Control}");
  await user.click(await screen.findByRole("button", { name: "Performance" }));
  const hours = () => core.settings["performance.quietHours"];
  const from = screen.getByLabelText("Quiet from");
  fireEvent.change(from, { target: { value: "22:00" } });
  expect(hours()).toBe("off");
  await user.click(screen.getByRole("switch", { name: "Quiet hours" }));
  expect(hours()).toBe("22:00-18:00");
  fireEvent.change(screen.getByLabelText("Quiet until"), { target: { value: "" } });
  expect(hours()).toBe("22:00-18:00");
  fireEvent.change(screen.getByLabelText("Quiet until"), { target: { value: "22:00" } });
  screen.getByText("Choose two different times");
  expect(hours()).toBe("22:00-18:00");
  fireEvent.change(screen.getByLabelText("Quiet until"), { target: { value: "07:00" } });
  expect(hours()).toBe("22:00-07:00");
  await expectAccessible();
  await user.click(screen.getByRole("switch", { name: "Quiet hours" }));
  expect(hours()).toBe("off");
});

test("folders are checked on opening only when that is switched on", async () => {
  const off = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  await open(off);
  expect(off.jobs).toHaveLength(1);
  const on = new SampleCore({ folders: [DOCUMENTS] });
  await open(on);
  await waitFor(() => expect(on.jobs).toHaveLength(2));
});

test("skipped items have a plain reason and something to do", async () => {
  const user = await open(new SampleCore({ folders: [DOCUMENTS, DOWNLOADS], settings: quiet }));
  await user.click(rail().getByRole("button", { name: "Activity" }));
  const row = (await screen.findByText("Tax-2023")).closest("tr");
  expect(row?.textContent).toBe("Tax-2023Access was deniedCheck the folder permissions");
});

test("Alerts lists what needs the person, with the one thing that helps", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS, DOWNLOADS], settings: quiet });
  const scan = core.jobs.find((job) => job.rootId === core.roots[1]?.id);
  if (scan) scan.state = "interrupted";
  core.disconnect(DOCUMENTS);
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Activity" }));
  await user.click(screen.getByRole("radio", { name: "Alerts (2)" }));
  screen.getByText(`${DOCUMENTS} can’t be reached`);
  screen.getByText(`The last scan of ${DOWNLOADS} did not finish`);
  await expectAccessible();
  await user.click(button(`Scan ${DOWNLOADS} again`));
  await screen.findByRole("radio", { name: "Alerts (1)" }, { timeout: 5000 });
  expect(screen.queryByText(`The last scan of ${DOWNLOADS} did not finish`)).toBeNull();
});

test("a scan that the person cancelled is not an alert", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  for (const job of core.jobs) job.state = "cancelled";
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Activity" }));
  await user.click(screen.getByRole("radio", { name: "Alerts" }));
  screen.getByText("Nothing needs your attention");
});

test("every change can be reached, however many there are", async () => {
  const core = new SampleCore({ folders: [DOWNLOADS], settings: quiet });
  core.organise = true;
  core.changesPage = 2;
  core.changes = [5, 4, 3, 2, 1].map((id) => ({
    id, by: "type", folder: `D:\\Sorted ${id}`, createdMs: Date.now(), state: "ended", moved: 1, kept: 0, returned: 0,
  }));
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Activity" }));
  await user.click(screen.getByRole("radio", { name: "Changes" }));
  for (const shown of [2, 4, 5]) {
    // oxlint-disable-next-line no-await-in-loop -- each page follows the one before
    await waitFor(() => expect(screen.getAllByRole("button", { name: /^Undo in/ })).toHaveLength(shown));
    // oxlint-disable-next-line no-await-in-loop
    if (shown < 5) await user.click(button("Show older changes"));
  }
  expect(screen.queryByRole("button", { name: "Show older changes" })).toBeNull();
});

test("a disconnected drive keeps its entries but its files cannot be opened", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  core.disconnect(DOCUMENTS);
  const user = await open(core);
  await user.click(await screen.findByRole("button", { name: "See folders" }));
  await screen.findByText("Unavailable");
  await user.click(rail().getByRole("button", { name: "Files" }));
  expect(await screen.findByRole("button", { name: "Open" })).toHaveProperty("disabled", true);
});

test("a damaged index is explained, and deleting it leads back to Welcome", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  const list = core.listRoots;
  core.listRoots = async () => {
    throw fail("INDEX_DAMAGED", "The index is damaged. Your files are not affected.");
  };
  const reset = core.resetIndex;
  core.resetIndex = async () => {
    core.listRoots = list;
    await reset();
  };
  const user = await open(core);
  screen.getByRole("heading", { level: 1, name: "The index is damaged" });
  await user.click(button("Delete index…"));
  await user.click(button("Delete index"));
  await screen.findByRole("heading", { name: "Welcome to Neofile" });
});

const names = () =>
  within(screen.getByRole("table"))
    .getAllByRole("row")
    .slice(1)
    .map((row) => row.textContent);

/** An index that is damaged until it is rebuilt. */
function damagedCore() {
  const core = new SampleCore({ folders: [DOCUMENTS, DOWNLOADS], settings: quiet });
  const list = core.listRoots;
  const rebuild = core.rebuildIndex;
  core.listRoots = async () => {
    throw fail("INDEX_DAMAGED", "The index is damaged. Your files are not affected.");
  };
  core.rebuildIndex = async () => {
    core.listRoots = list;
    return rebuild();
  };
  return core;
}

test("rebuilding a damaged index keeps the folders and scans them again", async () => {
  const core = damagedCore();
  const user = await open(core);
  await user.click(button("Rebuild index…"));
  await expectAccessible();
  await user.click(button("Rebuild index"));
  await screen.findByRole("heading", { name: "Overview" });
  await screen.findByText("The index was rebuilt. Your folders are being scanned again.");
  await waitFor(() => expect(core.jobs.filter((job) => job.state === "completed")).toHaveLength(2), { timeout: 4000 });
});

test("nothing is scanned after a rebuild that lost skip rules", async () => {
  const core = damagedCore();
  core.rebuilt.rulesKept = false;
  const user = await open(core);
  await user.click(button("Rebuild index…"));
  await user.click(button("Rebuild index"));
  expect((await screen.findByRole("alert")).textContent).toContain("some skip rules could not be read");
  expect(core.jobs).toHaveLength(0);
});

test("storage adds up by type, folder and drive, and lists the largest files", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS, DOWNLOADS], settings: quiet });
  core.disconnect(DOWNLOADS);
  const user = await open(core);
  screen.getByRole("region", { name: "What uses space" });
  await user.keyboard("{Control>}3{/Control}");
  await screen.findByText(/in 80 files\. These are file sizes added up/);
  screen.getByText("C: (512.0 GB)");
  screen.getByText("Not connected");
  screen.getByText("Files directly in Documents");
  await expectAccessible();
  await user.click(screen.getByRole("radio", { name: "Largest files" }));
  await user.click((await screen.findAllByRole("button", { name: /^Show .* in folder$/ }))[0] as HTMLElement);
  const largest = Math.max(...core.files.filter((file) => !file.missing).map((file) => file.size));
  expect(core.asked).toEqual([`reveal ${core.files.find((file) => file.size === largest)?.name}`]);
  const sizes = (list: typeof core.files) => list.map((file) => file.size).toSorted((a, b) => b - a);
  await user.click(button(/^Type/));
  await user.click(screen.getByRole("menuitemradio", { name: "PDF documents" }));
  const pdfs = core.files.filter((file) => file.extension === "pdf");
  await waitFor(() => expect(names()).toHaveLength(pdfs.length));
  expect(names().every((name) => name?.includes(".pdf"))).toBe(true);
  await user.click(button(/^Folder/));
  await user.click(screen.getByRole("menuitemradio", { name: DOCUMENTS }));
  const both = pdfs.filter((file) => file.displayFolder.startsWith(DOCUMENTS));
  await waitFor(() => expect(names()).toHaveLength(both.length));
  expect(names()[0]).toContain(both.find((file) => file.size === sizes(both)[0])?.name);
  await user.click(button(/^Size/));
  await user.click(screen.getByRole("menuitemradio", { name: "Over 100 MB" }));
  await user.click(await screen.findByRole("button", { name: "Clear filters" }));
  await waitFor(() => expect(names()).toHaveLength(80));
  await expectAccessible();
});

test("the overview sums up, and each number leads to its screen", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS, DOWNLOADS], settings: quiet });
  core.suggest({ kind: "extraCopies" }, "Extra copies", "Same contents.", core.files.slice(0, 2).map(core.entry));
  const user = await open(core);
  await screen.findByText(/in 80 files across/);
  screen.getByText("Everything is up to date.", { exact: false });
  await expectAccessible();
  // The bar names each part under it, and the parts are all the files.
  const types = within(await screen.findByRole("region", { name: "What uses space" }));
  const counts = types.getAllByRole("listitem").map((part) => Number(/(\d+) files?$/.exec(part.textContent ?? "")?.[1]));
  expect(counts.reduce((all, each) => all + each, 0)).toBe(80);
  const back = () => user.click(rail().getByRole("button", { name: "Overview" }));
  await user.click(button("2 folders"));
  await screen.findByRole("button", { name: `Manage ${DOCUMENTS}` });
  await back();
  await user.click(await screen.findByRole("button", { name: "Open Storage" }));
  await screen.findByText(/in 80 files\. These are file sizes added up/);
  await back();
  const [recent] = await screen.findAllByRole("button", { name: /^Open .+, in / });
  await user.click(recent as HTMLElement);
  expect(core.asked).toHaveLength(1);
  await user.click(await screen.findByRole("button", { name: "See all recent files" }));
  screen.getByRole("heading", { level: 1, name: "Recent files" });
  // Files is the whole list again the next time.
  await user.click(rail().getByRole("button", { name: "Files" }));
  await back();
  await user.click(rail().getByRole("button", { name: "Files" }));
  await screen.findByRole("grid");
  await back();
  await user.click(await screen.findByRole("button", { name: /^Review: Extra copies, 2 files/ }));
  await screen.findByRole("button", { name: "Find copies" });
});

test("the overview leads to the assistant, and its note about AI can be closed for good", async () => {
  const without = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  const first = await open(without);
  expect(screen.queryByRole("button", { name: "Set up AI" })).toBeNull();
  cleanup();

  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  core.giveAi();
  await open(core);
  await expectAccessible();
  await first.click(await screen.findByRole("button", { name: "Set up AI" }));
  await screen.findByText("Ask about your files");
  await first.click(rail().getByRole("button", { name: "Overview" }));
  await first.click(await screen.findByRole("button", { name: "Not now" }));
  await waitFor(() => expect(screen.queryByRole("button", { name: "Set up AI" })).toBeNull());
  expect(core.settings["general.askHintDone"]).toBe("on");
  cleanup();

  const ready = new SampleCore({ folders: [DOCUMENTS], settings: { ...quiet, "assistant.on": "on" } });
  ready.giveAi("Gemma 4 E2B");
  ready.organise = true;
  await open(ready);
  await expectAccessible();
  await first.type(await screen.findByRole("textbox", { name: /^Ask about your documents/ }), "When is it due?{Enter}");
  await screen.findByRole("heading", { level: 1, name: "Ask" });
  await screen.findByRole("heading", { name: "When is it due?" });

  await first.click(rail().getByRole("button", { name: "Overview" }));
  await first.click(await screen.findByRole("button", { name: "Summarise a folder" }));
  await screen.findByRole("combobox", { name: "Folder to summarise" });
  await first.click(rail().getByRole("button", { name: "Overview" }));
  await first.click(await screen.findByRole("button", { name: "Organise files" }));
  await screen.findByRole("heading", { level: 1, name: "Organise" });
  await first.click(rail().getByRole("button", { name: "Overview" }));
  await first.click(await screen.findByRole("button", { name: "Find copies" }));
  await screen.findByRole("heading", { level: 1, name: "Storage" });
  expect(screen.getByRole("radio", { name: "Duplicates" })).toHaveProperty("checked", true);
});

test("one bar goes on over all folders of a scan", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS, DOWNLOADS], settings: quiet, speed: 10 });
  const user = await open(core);
  await user.click(button("Scan now"));
  const shares: number[] = [];
  await waitFor(
    () => {
      const now = screen.queryByRole("progressbar")?.getAttribute("aria-valuenow");
      if (now) shares.push(Number(now));
      expect(core.jobs.every((job) => job.state === "completed")).toBe(true);
    },
    { timeout: 8000, interval: 50 },
  );
  expect(Math.max(...shares)).toBeGreaterThan(50);
  expect(shares).toEqual(shares.toSorted((a, b) => a - b));
}, 12_000);

test("the overview says what is missing, and one part that fails leaves the others", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS, DOWNLOADS], settings: quiet });
  core.disconnect(DOWNLOADS);
  const summary = core.getStorageSummary;
  core.getStorageSummary = () => Promise.reject(fail("UNAVAILABLE", "The index is busy."));
  const user = await open(core);
  await screen.findByText(/^1 folder is not up to date\./);
  await screen.findByText("Nothing to suggest now.");
  await screen.findByText("The index is busy.");
  await expectAccessible();
  core.getStorageSummary = summary;
  await user.click(button("Try again: What uses space"));
  await screen.findByText(/in 80 files across/);
  expect(screen.queryByText("The index is busy.")).toBeNull();
});

test("copies are found, paused, listed and shown in their folder, and nothing offers to delete", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS, DOWNLOADS], settings: quiet, speed: 30 });
  const user = await open(core);
  await user.keyboard("{Control>}3{/Control}");
  await user.click(screen.getByRole("radio", { name: "Duplicates" }));
  await user.click(await screen.findByRole("button", { name: "Find copies" }));
  await screen.findByRole("progressbar", { name: "Finding exact copies" });
  await user.click(button("Pause"));
  await screen.findByRole("heading", { name: "Finding copies is paused" });
  await expectAccessible();
  await user.click(button("Resume"));
  await screen.findByText(/^\d+ groups of exact copies\./, undefined, { timeout: 4000 });
  const first = within(screen.getByRole("table")).getAllByRole("button")[0] as HTMLElement;
  first.focus();
  await user.keyboard("{Enter}");
  expect(first.getAttribute("aria-expanded")).toBe("true");
  const places = await screen.findAllByRole("button", { name: /^Show .* in folder$/ });
  expect(places).toHaveLength(2);
  await user.click(places[1] as HTMLElement);
  expect(core.asked).toHaveLength(1);
  await expectAccessible();
  expect(screen.queryByRole("button", { name: /delete|remove/i })).toBeNull();
  await user.click(rail().getByRole("button", { name: "Activity" }));
  screen.getByText("Looked for exact copies");
});

test("the list of copies says when it is out of date, unfinished, empty or unreadable", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  core.checkedMs = Date.now();
  const user = await open(core);
  await user.keyboard("{Control>}3{/Control}");
  await user.click(screen.getByRole("radio", { name: "Duplicates" }));
  await screen.findByText("No exact copies found");
  screen.getByText(/Files were added or changed since/);
  core.listDuplicateGroups = () => Promise.reject(fail("UNAVAILABLE", "The index is busy. Try again."));
  await user.click(screen.getByRole("radio", { name: "By type" }));
  await user.click(screen.getByRole("radio", { name: "Duplicates" }));
  expect((await screen.findByRole("alert")).textContent).toContain("The index is busy");
});

test("details tell of copies and of contents that do not fit the name", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS, DOWNLOADS], settings: quiet });
  core.checkedMs = Date.now();
  core.unexpected.set("notes.md", "pdf");
  const user = await open(core);
  await user.keyboard("{Control>}k{/Control}notes.md");
  await screen.findByText("Its contents are of another type: PDF document.");
  await user.click(await screen.findByRole("button", { name: "Show copies" }));
  await screen.findByText(/groups of exact copies/);
});

test("what is inside a ZIP file is listed by folder, and nothing in it can be opened", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  const user = await open(core);
  await user.keyboard("{Control>}k{/Control}invoices-2024.zip");
  await user.click(await screen.findByRole("button", { name: "See what is inside" }));
  await screen.findByRole("heading", { name: "invoices-2024.zip" });
  await screen.findByText(/^5 files, 476\.8 MB unpacked/);
  screen.getByText("Not opened");
  screen.getByText(/Nested archives are not opened/);
  await expectAccessible();
  await user.click(button("Harbour walk"));
  await screen.findByText("IMG_0412.jpg");
  screen.getByText("Unsafe name");
  await expectAccessible();
  await user.click(button("invoices-2024.zip"));
  await screen.findByText("notes.txt");
  await user.click(button("Back to the files"));
  await screen.findByRole("grid");
  expect(core.asked).toEqual([]);

  core.archiveProblem = "suspicious_compression";
  await user.click(await screen.findByRole("button", { name: "See what is inside" }));
  expect((await screen.findByRole("alert")).textContent).toContain("could overload the PC");
  // A new search leaves it.
  await user.keyboard("{Control>}k{/Control}{Control>}a{/Control}notes");
  await screen.findByRole("grid");
});

test("what is inside a RAR file is listed, and nothing can be taken out", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  const [file] = core.files;
  if (file) Object.assign(file, { name: "holiday.rar", extension: "rar", archive: true });
  const user = await open(core);
  await user.keyboard("{Control>}k{/Control}holiday.rar");
  await user.click(await screen.findByRole("button", { name: "See what is inside" }));
  await screen.findByText(/as a RAR\. Listed without extracting\./);
  expect(screen.queryByRole("checkbox")).toBeNull();
  expect(screen.queryByRole("button", { name: /Extract/ })).toBeNull();
  await expectAccessible();
});

test("a search is saved by name, run again with current results, renamed and deleted", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  const user = await open(core);
  await user.keyboard("{Control>}k{/Control}invoice");
  await user.click(await screen.findByRole("button", { name: "Type: Any type" }));
  await user.click(screen.getByRole("menuitemradio", { name: "PDF documents" }));
  await user.click(button("Date: Any date"));
  await user.click(screen.getByRole("menuitemradio", { name: "Past 7 days" }));
  await user.click(button("Saved searches: Saved"));
  await user.click(screen.getByRole("menuitem", { name: "Save this search…" }));
  screen.getByText("“invoice”, PDF documents, Past 7 days");
  await user.type(screen.getByRole("textbox", { name: "Name" }), "Invoices{Enter}");
  await waitFor(() => expect(core.saved).toHaveLength(1));
  // The words are kept, not the day they stood for.
  expect(core.saved[0]?.search).toMatchObject({ type: "pdf", period: "week", modifiedAfterMs: null });

  await user.click(button("Clear type filter"));
  await user.click(button("Saved searches: Saved"));
  await user.click(screen.getByRole("menuitem", { name: "All saved searches" }));
  await screen.findByRole("heading", { name: "Saved searches" });
  await screen.findByText(/PDF documents, Past 7 days, \d+ files/);
  await expectAccessible();
  await user.click(button("New saved search"));
  await user.type(screen.getByRole("textbox", { name: "Name" }), "invoices{Enter}");
  expect((await screen.findByText("A saved search has this name already.")).getAttribute("role")).toBe("alert");
  await user.click(button("Cancel"));
  await user.click(button("Rename Invoices"));
  await user.type(screen.getByRole("textbox", { name: "Name" }), " this week{Enter}");
  await user.click(await screen.findByRole("button", { name: "Run Invoices this week" }));
  await screen.findByRole("grid");
  button("Type: PDF documents");
  button("Date: Past 7 days");

  await user.click(button("Saved searches: Saved"));
  await user.click(screen.getByRole("menuitem", { name: "All saved searches" }));
  await user.click(await screen.findByRole("button", { name: "Delete Invoices this week" }));
  await user.click(button("Delete"));
  await screen.findByText("No saved searches yet");
});

test("text is found inside documents, shown at its place and can be switched off", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  core.write("Invoice-0412-Harbour-Print.pdf", "First page.", "Pay within thirty days.", "<b>Late</b> payment.", "Last page.");
  core.write("notes.md", "Pay the plumber.");
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Files" }));
  await user.click(screen.getByRole("radio", { name: "Inside files" }));
  screen.getByText(/The text of 2 documents can be searched/);
  await user.type(screen.getByRole("textbox"), "pay");
  const list = await screen.findByRole("listbox", { name: "Places inside files" });
  await waitFor(() => expect(within(list).getAllByRole("option")).toHaveLength(3));
  const options = within(list).getAllByRole("option");
  expect(options[0]?.textContent).toContain("Page 2");
  expect(options[0]?.querySelector("mark")?.textContent).toBe("Pay");
  // The preview starts at the place that was found, and markup in a document is only text.
  const text = await screen.findByRole("group", { name: "Text of the document" });
  expect(text.textContent).toBe("Page 2Pay within thirty days.Page 3<b>Late</b> payment.");
  await expectAccessible();
  await user.click(button("Earlier text"));
  await waitFor(() => expect(text.textContent).toContain("First page."));
  expect(button("Earlier text")).toHaveProperty("disabled", true);
  list.focus();
  await user.keyboard("{ArrowDown}{Enter}{Control>}{Enter}{/Control}");
  await waitFor(() => expect(core.asked).toEqual(["open Invoice-0412-Harbour-Print.pdf", "reveal Invoice-0412-Harbour-Print.pdf"]));
  await user.type(screen.getByRole("textbox"), "xyz");
  await screen.findByText(/was not found inside your files/);

  await user.keyboard("{Control>},{/Control}");
  await user.click(button("Search"));
  await user.click(screen.getByRole("switch", { name: "Search inside documents" }));
  await waitFor(() => expect(core.settings["search.contents"]).toBe("off"));
  await user.click(rail().getByRole("button", { name: "Files" }));
  // Nothing is stored until the person agrees.
  screen.getByText(/The index is not encrypted/);
  // It has not looked, so it gives no count.
  expect(screen.queryByText(/best match first/)).toBeNull();
  await expectAccessible();
  await user.click(button("Read my documents"));
  await waitFor(() => expect(core.jobs[0]?.kind).toBe("texts"));
  expect(core.settings["search.contents"]).toBe("on");
  await user.click(rail().getByRole("button", { name: "Activity" }));
  await screen.findByText("Read new and changed documents");
});

test("a slow search inside files says that it is still looking", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  core.write("notes.md", "Pay the plumber.");
  core.searchContents = () => new Promise(() => {});
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Files" }));
  await user.click(screen.getByRole("radio", { name: "Inside files" }));
  await user.type(screen.getByRole("textbox"), "pay");
  await screen.findByText("Searching…");
});

test("scanned pages are read in the languages chosen, and only offered when that can work", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  core.write("Invoice-0412-Harbour-Print.pdf", "First page.");
  const user = await open(core);
  await user.keyboard("{Control>},{/Control}");
  await user.click(button("Search"));
  const choice = screen.getByRole("combobox", { name: "Read scanned pages" });
  expect(choice).toHaveProperty("value", "off");
  await user.selectOptions(choice, "English and Hindi");
  await waitFor(() => expect(core.jobs[0]?.kind).toBe("texts"));
  expect(core.settings["scan.ocr"]).toBe("eng+hin");
  expect(core.settings["scan.photos"]).toBe("off");
  const jobs = core.jobs.length;
  await user.click(await screen.findByRole("switch", { name: "Read text in photos" }));
  await waitFor(() => expect(core.settings["scan.photos"]).toBe("on"));
  await waitFor(() => expect(core.jobs.length).toBeGreaterThanOrEqual(jobs));
  await expectAccessible();
  await user.click(screen.getByRole("switch", { name: "Search inside documents" }));
  await waitFor(() => expect(screen.queryByRole("combobox", { name: "Read scanned pages" })).toBeNull());

  core.scans = false;
  await user.click(screen.getByRole("switch", { name: "Search inside documents" }));
  await waitFor(() => expect(core.settings["search.contents"]).toBe("on"));
  await waitFor(() => expect(screen.queryByRole("combobox", { name: "Read scanned pages" })).toBeNull());
});

test("nothing about document text is shown while documents are not read", async () => {
  const user = await open(new SampleCore({ folders: [DOCUMENTS], settings: quiet }));
  await user.click(rail().getByRole("button", { name: "Files" }));
  expect(screen.queryByText("Inside files")).toBeNull();
  await user.keyboard("{Control>},{/Control}");
  await user.click(button("Search"));
  expect(screen.queryByText("Search inside documents")).toBeNull();
});

test("settings apply at once, are stored, and go back if they were not stored", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  const user = await open(core);
  await user.keyboard("{Control>},{/Control}");
  await user.click(button("Appearance"));
  const { dataset } = document.documentElement;
  await user.click(screen.getByRole("radio", { name: "Neofile Dark" }));
  await user.click(screen.getByRole("radio", { name: "Pine" }));
  await user.click(screen.getByRole("radio", { name: "Compact" }));
  expect(dataset).toMatchObject({ theme: "dark", accent: "pine", density: "compact" });
  expect(core.settings).toMatchObject({ "appearance.theme": "dark", "appearance.accent": "pine" });
  core.setSetting = () => Promise.reject(fail("UNAVAILABLE", "The index is busy."));
  await user.click(screen.getByRole("radio", { name: "Neofile Light" }));
  await screen.findByText(/That setting was not saved/);
  expect(dataset.theme).toBe("dark");
});

test("settings are exported, imported after a look, and reset", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  const user = await open(core);
  await user.keyboard("{Control>},{/Control}");
  await user.click(button("Privacy and data"));
  await user.click(button("Export settings"));
  await expectAccessible();
  await user.click(button("Choose where to save"));
  await waitFor(() => expect(core.exported).toEqual([false]));
  await user.click(button("Export settings"));
  await user.click(screen.getByRole("switch", { name: "Include skip rules" }));
  await user.click(button("Choose where to save"));
  await waitFor(() => expect(core.exported).toEqual([false, true]));

  // A cancelled dialog changes nothing and shows nothing.
  await user.click(button("Import settings"));
  expect(screen.queryByRole("dialog")).toBeNull();
  core.importFile = {
    settings: { "appearance.theme": "dark", "scan.skipHidden": "off" },
    rules: [{ kind: "extension", pattern: "bak" }],
  };
  await user.click(button("Import settings"));
  const dialog = within(await screen.findByRole("dialog", { name: "Import these settings?" }));
  dialog.getByText("Match the system now, then Neofile Dark");
  dialog.getByText("*.bak");
  expect(core.settings["appearance.theme"]).toBe("system");
  await expectAccessible();
  await user.click(dialog.getByRole("button", { name: "Import" }));
  await waitFor(() => expect(core.settings["appearance.theme"]).toBe("dark"));
  expect(core.settings["scan.skipHidden"]).toBe("on");
  await waitFor(() => expect(document.documentElement.dataset["theme"]).toBe("dark"));
  await user.click(button("Import settings"));
  await user.click(await screen.findByRole("switch", { name: "Change these too" }));
  await user.click(button("Import"));
  await waitFor(() => expect(core.settings["scan.skipHidden"]).toBe("off"));

  await user.click(button("Reset all settings"));
  await user.click(button("Reset settings"));
  await waitFor(() => expect(core.settings["scan.skipHidden"]).toBe("on"));
  expect(core.settings["general.welcomeDone"]).toBe(quiet["general.welcomeDone"]);
  expect(core.roots).toHaveLength(1);
});

test("notifications are chosen in Settings, and names in them are off at first", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  const user = await open(core);
  await user.keyboard("{Control>},{/Control}");
  await user.click(button("Notifications"));
  screen.getByRole("switch", { name: "A long scan has finished", checked: false });
  screen.getByRole("switch", { name: "Something needs attention", checked: true });
  screen.getByRole("switch", { name: "Show folder names in notifications", checked: false });
  await user.click(screen.getByRole("switch", { name: "A long scan has finished" }));
  await waitFor(() => expect(core.settings["notify.scanDone"]).toBe("on"));
  await expectAccessible();
});

test("settings the core does not support are not shown", async () => {
  const settings = { "scan.skipSystem": "on", "scan.skipHidden": "on", "privacy.redactLogs": "on" };
  const user = await open(new SampleCore({ folders: [DOCUMENTS], settings }));
  await user.keyboard("{Control>},{/Control}");
  const sections = within(screen.getByRole("navigation", { name: "Settings sections" })).getAllByRole("button");
  expect(sections.map((each) => each.textContent)).toEqual(["Profile and lock", "Folders and scans", "Privacy and data", "Shortcuts", "About"]);
  expect(screen.queryByText("Check for changes when Neofile opens")).toBeNull();
  // A shortcut for an unsupported setting still works until the window closes.
  await user.keyboard("{Control>}b{/Control}{Control>}b{/Control}{Control>}b{/Control}");
  expect(document.querySelector(".frame")?.getAttribute("data-names")).toBe("icons");
  expect(screen.queryByText(/was not saved/)).toBeNull();
});

test("folders can be managed and removed, and skip rules edited", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  const user = await open(core);
  await user.click(await screen.findByRole("button", { name: "1 folder" }));
  await user.click(await screen.findByRole("button", { name: `Manage ${DOCUMENTS}` }));
  await expectAccessible();
  await user.type(await screen.findByRole("textbox", { name: "Folder name" }), "Old/bad");
  await user.click(button("Add"));
  await screen.findByText(/Enter a plain name/);
  await user.clear(screen.getByRole("textbox", { name: "Folder name" }));
  await user.type(screen.getByRole("textbox", { name: "Folder name" }), "Old backups");
  await user.click(button("Add"));
  await user.click(await screen.findByRole("button", { name: "Stop skipping Old backups" }));
  await waitFor(() => expect(core.exclusions).toHaveLength(3));
  await user.click(button("Remove folder"));
  screen.getByRole("heading", { name: `Remove ${DOCUMENTS}?` });
  await user.click(button("Remove folder"));
  await screen.findByRole("heading", { name: "Choose the folders to search" });
});

test("folders are removed from the overview, and after the last one it starts again without Welcome", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS, DOWNLOADS], settings: quiet });
  const user = await open(core);
  for (const folder of [DOCUMENTS, DOWNLOADS]) {
    await user.click(await screen.findByRole("button", { name: "Remove folder" }));
    await user.click(await screen.findByRole("menuitem", { name: folder }));
    const dialog = within(await screen.findByRole("dialog", { name: `Remove ${folder}?` }));
    dialog.getByText(/No file on your drive is changed\./);
    await user.click(dialog.getByRole("button", { name: "Remove folder" }));
    await waitFor(() => expect(core.roots.some(({ displayPath }) => displayPath === folder)).toBe(false));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  }
  await screen.findByRole("heading", { name: "Choose the folders to search" });
  expect(screen.queryByText(/Welcome/)).toBeNull();
  rail().getByRole("button", { name: "Settings" });
  await expectAccessible();
});

test("the navigation and the details pane can be made wider, and go back to their usual width", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Files" }));
  const navigation = screen.getByRole("separator", { name: "Width of the navigation" });
  navigation.focus();
  await user.keyboard("{End}");
  await waitFor(() => expect(core.settings["appearance.railWidth"]).toBe("240"));
  // Past its narrowest, only the icons stay.
  await user.keyboard("{Home}");
  await waitFor(() => expect(core.settings["appearance.sidebar"]).toBe("icons"));
  const details = await screen.findByRole("separator", { name: "Width of the details pane" });
  details.focus();
  await user.keyboard("{ArrowLeft}");
  await waitFor(() => expect(core.settings["appearance.detailsWidth"]).toBe("240"));
  await expectAccessible();
  await user.dblClick(details);
  await waitFor(() => expect(core.settings["appearance.detailsWidth"]).toBe("auto"));
  await user.dblClick(navigation);
  await waitFor(() => expect(core.settings["appearance.railWidth"]).toBe("auto"));
  expect(core.settings["appearance.sidebar"]).toBe("names");
});

test("quick actions run what is typed", async () => {
  const user = await open(new SampleCore({ folders: [DOCUMENTS], settings: quiet }));
  await user.keyboard("{Control>}{Shift>}k{/Shift}{/Control}");
  await expectAccessible();
  // What starts a word comes before what is inside one, as in "question".
  await user.type(screen.getByRole("combobox"), "st");
  expect(screen.getAllByRole("option").map(({ textContent }) => textContent)).toEqual(["StorageCtrl+3", "Storage suggestions"]);
  await user.clear(screen.getByRole("combobox"));
  await user.type(screen.getByRole("combobox"), "priv{Enter}");
  screen.getByRole("heading", { name: "Privacy" });
});

test("a hostile file name is shown as text", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  const name = "<img src=x onerror=alert(1)>.txt";
  Object.assign(core.files[0] ?? {}, { name, extension: "txt", displayFolder: "D:\\" });
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Files" }));
  await waitFor(() => expect(document.body.textContent).toContain(name));
  expect(document.querySelector("img")).toBeNull();
});

test("damage found while searching offers to rebuild the index", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  core.searchFiles = async () => {
    throw fail("INDEX_DAMAGED", "The index is damaged. Your files are not affected.");
  };
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Files" }));
  await screen.findByRole("heading", { name: "The index is damaged" });
  button("Rebuild index…");
});

test("a folder is not removed while it is being scanned", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], scanned: false, settings: quiet, speed: 1 });
  const user = await open(core);
  await user.click(button("Scan now"));
  await user.click(await screen.findByRole("button", { name: "1 folder" }));
  await user.click(await screen.findByRole("button", { name: /Manage/ }));
  await user.click(button("Remove folder"));
  await user.click(button("Remove folder"));
  await screen.findByText(/Cancel the scan first/);
  expect(core.roots).toHaveLength(1);
});

test("the theme follows Windows, now and when it changes", async () => {
  const real = window.matchMedia.bind(window);
  let dark = true;
  const listeners = new Set<() => void>();
  window.matchMedia = (query) =>
    query.includes("color-scheme")
      ? ({
          get matches() {
            return dark;
          },
          addEventListener: (_type: string, changed: () => void) => listeners.add(changed),
          removeEventListener: (_type: string, changed: () => void) => listeners.delete(changed),
        } as unknown as MediaQueryList)
      : real(query);
  try {
    await open(new SampleCore({ folders: [DOCUMENTS], settings: quiet }));
    expect(document.documentElement.dataset.theme).toBe("dark");
    dark = false;
    act(() => listeners.forEach((changed) => changed()));
    await waitFor(() => expect(document.documentElement.dataset.theme).toBe("light"));
  } finally {
    window.matchMedia = real;
  }
});

test("a file is put in collections and given tags, found there, and taken out again", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  const user = await open(core);
  await user.keyboard("{Control>}6{/Control}");
  await screen.findByText("No collections or tags yet");
  for (const name of ["Office move", "Tax 2025"]) {
    await user.click(button("New collection"));
    await user.type(screen.getByRole("textbox", { name: "Name" }), `${name}{Enter}`);
    await screen.findByRole("button", { name: new RegExp(`^${name} ?0 files`) });
  }
  await user.click(button("New collection"));
  await user.type(screen.getByRole("textbox", { name: "Name" }), "tax 2025{Enter}");
  expect((await screen.findByRole("alert")).textContent).toContain("already");
  await user.click(button("Cancel"));

  await user.keyboard("{Control>}k{/Control}Invoice-tracker.xlsx");
  await waitFor(() => expect(rows()).toHaveLength(1));
  await user.click(await screen.findByRole("button", { name: "Add tags, collections or a note" }));
  const dialog = within(await screen.findByRole("dialog", { name: "Tags, collections and note" }));
  await user.click(await dialog.findByRole("checkbox", { name: "Tax 2025" }));
  await user.click(dialog.getByRole("checkbox", { name: "Office move" }));
  await user.type(dialog.getByRole("combobox", { name: "Tags" }), "urgent{Enter}");
  dialog.getByRole("button", { name: "Take off urgent" });
  // The same tag again is said, not silently dropped.
  await user.type(dialog.getByRole("combobox", { name: "Tags" }), "Urgent{Enter}");
  dialog.getByText("This file already has the tag “urgent”.");
  dialog.getByText("6 / 50");
  await user.clear(dialog.getByRole("combobox", { name: "Tags" }));
  expect(dialog.queryByText(/already has the tag/)).toBeNull();
  // Only letters and spaces go in, of any language.
  await user.type(dialog.getByRole("combobox", { name: "Tags" }), "tax-2025!");
  dialog.getByText("Tags can only have letters and spaces.");
  expect(dialog.getByRole("combobox", { name: "Tags" })).toHaveProperty("value", "tax");
  await user.clear(dialog.getByRole("combobox", { name: "Tags" }));
  expect(onlyLetters("हिन्दी बिल #1, café")).toBe("हिन्दी बिल  café");
  // A tag that is typed but not added yet is saved too.
  await user.type(dialog.getByRole("combobox", { name: "Tags" }), "receipts");
  await expectAccessible();
  await user.click(dialog.getByRole("button", { name: "Save" }));
  const details = within(screen.getByRole("complementary", { name: "Details" }));
  await details.findByText("receipts");
  details.getByText("Tax 2025");

  await user.click(rail().getByRole("button", { name: "Collections" }));
  await screen.findByRole("button", { name: /^Tag: urgent ?1 file$/ });
  await user.click(button(/^Tax 2025 ?1 file$/));
  await screen.findByRole("cell", { name: "Invoice-tracker.xlsx" });
  await expectAccessible();
  await user.click(button("Show Invoice-tracker.xlsx in folder"));
  expect(core.asked).toEqual(["reveal Invoice-tracker.xlsx"]);
  await user.click(button("Take Invoice-tracker.xlsx out of this collection"));
  await screen.findByText("No files here");
  await user.click(button("Delete collection"));
  await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Delete collection" }));
  await screen.findByRole("button", { name: /^Office move ?1 file$/ });
  expect(core.groups.map(({ name }) => name).toSorted()).toEqual(["Office move", "receipts", "urgent"]);
  expect(core.files).toHaveLength(40);
});

const star = () => screen.findByRole("button", { name: "Bookmark" });

test("a file is bookmarked, given a note, and both are listed", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  const user = await open(core);
  await user.keyboard("{Control>}k{/Control}Invoice-tracker.xlsx");
  await waitFor(() => expect(rows()).toHaveLength(1));
  expect((await star()).getAttribute("aria-pressed")).toBe("false");
  await user.click(await star());
  await waitFor(async () => expect((await star()).getAttribute("aria-pressed")).toBe("true"));
  await user.click(button("Add tags, collections or a note"));
  const field = await screen.findByRole("textbox", { name: "Note" });
  await waitFor(() => expect(field).toHaveProperty("disabled", false));
  await user.type(field, "Warranty runs until November.{Enter}Ask first.");
  screen.getByText("40 / 2,000");
  // Too much is never cut off unseen. It can't be saved until it is shorter.
  const written = (field as HTMLTextAreaElement).value;
  fireEvent.change(field, { target: { value: "a".repeat(2000) } });
  expect(within(screen.getByRole("dialog")).getByRole("button", { name: "Save" })).toHaveProperty("disabled", false);
  fireEvent.change(field, { target: { value: "a".repeat(2003) } });
  screen.getByText("This note is too long. Remove 3 characters to save.");
  expect(within(screen.getByRole("dialog")).getByText("Save").closest("button")).toHaveProperty("disabled", true);
  fireEvent.change(field, { target: { value: written } });
  await expectAccessible();
  await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Save" }));
  const details = within(screen.getByRole("complementary", { name: "Details" }));
  await details.findByText(/^Warranty runs until November\.\s+Ask first\.$/);

  await user.click(rail().getByRole("button", { name: "Collections" }));
  await user.click(await screen.findByRole("button", { name: /^Notes ?1 file$/ }));
  await screen.findByText(/^Warranty runs/);
  expect(screen.queryByRole("button", { name: /^(Rename|Delete|Take)/ })).toBeNull();
  await expectAccessible();
  await user.click(button("Change the note of Invoice-tracker.xlsx"));
  const again = await screen.findByRole("textbox", { name: "Note" });
  await waitFor(() => expect(again).toHaveProperty("value", "Warranty runs until November.\nAsk first."));
  await user.clear(again);
  await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Save" }));
  // Its last note is gone, and so is the list.
  await user.click(await screen.findByRole("button", { name: /^Bookmarks ?1 file$/ }));
  await user.click(await screen.findByRole("button", { name: "Take Invoice-tracker.xlsx out of this list" }));
  await screen.findByText("No collections or tags yet");
  expect(core.files.some(({ bookmarked, note }) => bookmarked || note)).toBe(false);
});

test("old files and empty folders are shown as facts, never as safe to delete", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  for (const file of core.files.slice(0, 2)) file.modifiedMs = new Date(2020, 1, 1).getTime();
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Storage" }));
  await user.click(screen.getByRole("radio", { name: "Old and empty" }));
  screen.getByText("Old or unused does not mean safe to delete. Open the folder and decide.");
  const old = within(await screen.findByRole("region", { name: "Not changed in 3 years" }));
  await waitFor(() => expect(old.getAllByRole("button")).toHaveLength(2));
  await user.click(old.getByRole("button", { name: "Show Laptop-Invoice-2025.pdf" }));
  await user.click(button("Look for more"));
  await user.click(await screen.findByRole("button", { name: "Show D:\\Documents\\New folder" }));
  expect(core.asked).toEqual(["reveal Laptop-Invoice-2025.pdf", "reveal D:\\Documents\\New folder"]);
  expect(screen.queryByRole("button", { name: /delete|clean|remove/i })).toBeNull();
  await expectAccessible();
});

test("similar documents are called likely, with the reason, and compared side by side", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: allSettings({ "scan.onOpen": "off", "search.contents": "off" }) });
  core.write("notes.md", "Goal", "The work ends in February.");
  core.write("Invoice-template.docx", "Goal", "The work ends in March.", "Risks: low-memory PCs.");
  core.similar = [["notes.md", "Invoice-template.docx", 85]];
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Storage" }));
  await user.click(screen.getByRole("radio", { name: "Similar" }));
  // Nothing is compared before documents may be read.
  screen.getByText("Find similar documents");
  expect(screen.queryByRole("table")).toBeNull();
  await user.click(button("Read my documents"));
  await screen.findByRole("region", { name: "Likely related to notes.md" });
  screen.getByText("About 85% of the wording in common");
  await expectAccessible();

  await user.click(button("Compare notes.md with Invoice-template.docx"));
  await screen.findByText("Change 1 of 2");
  screen.getByText("12 unchanged lines hidden");
  await expectAccessible();
  expect(button("Previous change")).toHaveProperty("disabled", true);
  await user.click(button("Next change"));
  screen.getByText("Change 2 of 2");
  expect(document.activeElement?.textContent).toContain("Not in this file");
  expect(button("Next change")).toHaveProperty("disabled", true);
  // The keys do what the buttons do.
  await user.keyboard("p");
  expect(document.activeElement?.textContent).toContain("The work ends in March.");
  await user.keyboard("{F7}");
  screen.getByText("Change 2 of 2");
  // Each difference leads to both originals.
  await user.click(button("Page 2: open notes.md"));
  await user.click(button("Page 2: open Invoice-template.docx"));
  expect(core.asked).toEqual(["open notes.md", "open Invoice-template.docx"]);
  await user.click(button("Back to similar documents"));
  await screen.findByRole("region", { name: "Likely related to notes.md" });
});

test("shortcuts can be changed, and keys that clash are refused with a clear message", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  const user = await open(core);
  await user.keyboard("{Control>},{/Control}");
  const sections = within(screen.getByRole("navigation", { name: "Settings sections" }));
  await user.click(sections.getByRole("button", { name: "Shortcuts" }));
  expect(screen.getByRole("combobox", { name: "Set of shortcuts" })).toHaveProperty("value", "none");
  await user.type(screen.getByRole("textbox", { name: "Find a shortcut" }), "folder");
  await user.click(button("Change shortcut: Show in folder"));
  const box = screen.getByRole("textbox", { name: "New keys" });
  await user.click(box);
  await user.keyboard("{Control>}k{/Control}");
  expect(screen.getByRole("alert").textContent).toBe("Ctrl+K is already used by “Go to search”. Choose another.");
  expect(button("Save")).toHaveProperty("disabled", true);
  await expectAccessible();
  await user.keyboard("{Control>}c{/Control}");
  expect(screen.getByRole("alert").textContent).toContain("editing text");
  await user.keyboard("j");
  expect(screen.getByRole("alert").textContent).toContain("Hold Ctrl");
  await user.keyboard("{Control>}{Shift>}J{/Shift}{/Control}");
  expect(screen.getByRole("alert").textContent).toBe("");
  await user.click(button("Save"));
  expect(core.settings["shortcuts.keys"]).toBe("reveal:ctrl+shift+j");

  await user.keyboard("{Control>}k{/Control}setup-tool.exe");
  await waitFor(() => expect(rows()).toHaveLength(1));
  await user.keyboard("{ArrowDown}{Control>}{Enter}{/Control}");
  expect(core.asked).toEqual([]);
  await user.keyboard("{Control>}{Shift>}J{/Shift}{/Control}");
  expect(core.asked).toEqual(["reveal setup-tool.exe"]);

  await user.keyboard("{Control>},{/Control}");
  await user.selectOptions(screen.getByRole("combobox", { name: "Set of shortcuts" }), "Usual");
  await waitFor(() => expect(core.settings["shortcuts.keys"]).toBe("none"));
});

test("shortcuts that were swapped are read, and broken ones fall back to the usual keys", () => {
  expect(readKeys("search:ctrl+i details:ctrl+k")).toMatchObject({ search: "ctrl+i", details: "ctrl+k" });
  const usual = readKeys("none");
  // Keys that another action has as its usual ones leave that one without.
  expect(readKeys("search:ctrl+i")).toEqual({ ...usual, search: "ctrl+i", details: "" });
  for (const bad of ["search:ctrl+i details:ctrl+i", "search:ctrl+c", "open:ctrl+j", "unknown:ctrl+j", ":", "search:"]) {
    expect(readKeys(bad)).toEqual(usual);
  }
  expect(writeKeys({ ...usual, names: "ctrl++" })).toBe("names:ctrl++");
  expect(keyNames("ctrl++")).toEqual(["Ctrl", "+"]);
  expect(keyNames("ctrl+shift+enter")).toEqual(["Ctrl", "Shift", "Enter"]);
});

const box = (name: string) => screen.getByRole("checkbox", { name: `Move ${name}` });

test("nothing moves before it is approved, taken names are left out, and moves can be undone", async () => {
  const core = new SampleCore({ folders: [DOWNLOADS], settings: quiet });
  core.organise = true;
  const loose = core.files.filter((file) => file.displayFolder === DOWNLOADS);
  const taken = loose[0]?.name ?? "";
  core.taken.add(taken);
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Organise" }));
  await user.click(await screen.findByRole("button", { name: "Show the plan" }));
  await screen.findByRole("heading", { name: "Organise Downloads" });
  screen.getByText("Nothing has moved yet. Check each change, then approve.");
  await expectAccessible();
  expect(core.changes).toEqual([]);
  expect(box(taken)).toHaveProperty("checked", false);
  screen.getByText(/Neofile never overwrites/);
  const possible = loose.filter((file) => !file.cloudOnly && file.name !== taken);
  // One is taken out by hand.
  const left = possible[0]?.name ?? "";
  await user.click(box(left));
  await user.click(button(new RegExp(`^Move ${possible.length - 1} file`)));
  await screen.findByRole("heading", { name: new RegExp(`^${possible.length - 1} files? moved$`) });
  expect(core.changes[0]?.moved).toBe(possible.length - 1);
  const { items } = await core.listChangeItems(core.changes[0]?.id ?? 0);
  expect(items.map((item) => item.from)).not.toContain(left);
  expect(items.map((item) => item.from)).not.toContain(taken);

  await user.click(rail().getByRole("button", { name: "Activity" }));
  await user.click(screen.getByRole("radio", { name: "Changes" }));
  await user.click(await screen.findByRole("button", { name: `Files of ${DOWNLOADS}` }));
  await expectAccessible();
  await user.click(button(`Undo in ${DOWNLOADS}`));
  await screen.findByText(/files? moved back$/);
  expect(screen.queryByRole("button", { name: `Undo in ${DOWNLOADS}` })).toBeNull();
});

test("a rule is tried before it is turned on, and what it suggests is approved like any other plan", async () => {
  const core = new SampleCore({ folders: [DOWNLOADS], files: 12, settings: quiet });
  core.organise = true;
  const loose = core.files.filter((file) => file.displayFolder === DOWNLOADS).length;
  expect(loose).toBeGreaterThan(1);
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Organise" }));
  await user.click(screen.getByRole("radio", { name: "Rules" }));
  await screen.findByText("No rules yet");
  await expectAccessible();
  await user.click(button("New rule"));
  await expectAccessible();
  await user.click(button("Save, turned off"));
  await screen.findByText("Give the rule a name.");
  await user.type(screen.getByRole("textbox", { name: "Name" }), "Sort them");
  await user.type(screen.getByRole("textbox", { name: /^Folder, inside/ }), "Sorted");
  await user.type(screen.getByRole("textbox", { name: "Larger than, in MB" }), "x");
  await user.click(button("Preview matches"));
  await screen.findByText("Enter sizes as numbers of MB, such as 2.5.");
  await user.clear(screen.getByRole("textbox", { name: "Larger than, in MB" }));
  await user.click(button("Preview matches"));
  await screen.findByText(`${loose} existing files would match.`);
  await user.click(button("Save, turned off"));
  const on = await screen.findByRole("switch", { name: "Use Sort them" });
  expect(on).toHaveProperty("checked", false);
  expect(core.rules[0]?.choices).toMatchObject({ changed: false, types: [], action: { kind: "move", to: "Sorted" } });

  // Closing the look turns nothing on.
  await user.click(on);
  await screen.findByText(`${loose} existing files would match.`);
  await expectAccessible();
  await user.click(button("Cancel"));
  expect(core.rules[0]?.on).toBe(false);
  await user.click(screen.getByRole("switch", { name: "Use Sort them" }));
  await waitFor(() => expect(button("Turn on")).toHaveProperty("disabled", false));
  await user.click(button("Turn on"));
  await user.click(await screen.findByRole("button", { name: `Show suggestions for ${DOWNLOADS}` }));
  await screen.findByRole("heading", { name: "Suggested by your rules" });
  await expectAccessible();
  expect(core.changes).toEqual([]);
  await user.click(button(`Move ${loose} files`));
  await screen.findByRole("heading", { name: `${loose} files moved` });
  expect(core.changes[0]).toMatchObject({ by: "rules", moved: loose });
  await user.click(button("Done"));
  await user.click(await screen.findByRole("button", { name: "Delete Sort them" }));
  await user.click(button("Delete rule"));
  await screen.findByText("No rules yet");
});

test("a rule that only tells lists the files, and they can be cleared", async () => {
  const core = new SampleCore({ folders: [DOWNLOADS], files: 12, settings: quiet });
  core.organise = true;
  const { name } = core.files.find((file) => file.displayFolder === DOWNLOADS)!;
  const id = await core.saveRule(null, {
    name: "Tell me",
    folder: core.roots[0]!.id,
    below: false,
    changed: false,
    types: [],
    nameWords: [],
    textWords: [],
    largerThan: null,
    smallerThan: null,
    action: { kind: "tell" },
  });
  core.rules = core.rules.map((rule) => ({ ...rule, on: rule.id === id }));
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Organise" }));
  await user.click(screen.getByRole("radio", { name: "Rules" }));
  await user.click(await screen.findByRole("button", { name: `Show suggestions for ${DOWNLOADS}` }));
  await screen.findByRole("region", { name: "Your rules noticed" });
  await user.click(button(`Show ${name} in its folder`));
  expect(core.asked).toEqual([`reveal ${name}`]);
  await expectAccessible();
  await user.click(button("Clear these suggestions"));
  await user.click(await screen.findByRole("button", { name: `Show suggestions for ${DOWNLOADS}` }));
  await screen.findByText("No suggestions now");
});

test("where a file was is looked up by name, with how sure the answer is", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], files: 5, settings: quiet });
  const file = core.files[0]!;
  core.formerPlaces = [
    { name: "budget.xlsx", displayFolder: "D:\\Documents\\Old", noticedMs: Date.now(), now: "maybe", files: [{ file, howSure: "sameContents" }] },
    { name: "budget-draft.xlsx", displayFolder: DOCUMENTS, noticedMs: Date.now(), now: "notListed", files: [] },
  ];
  const user = await open(core);
  await user.type(screen.getByRole("textbox", { name: "Search files by name or folder" }), "budget");
  await user.click(await screen.findByRole("button", { name: "Where did my file go?" }));
  await screen.findByRole("heading", { name: "Where did my file go?" });
  await screen.findByText(/It can also be a copy that was always there/);
  screen.getByText(/It cannot recover deleted files/);
  await expectAccessible();
  await user.click(button(`Show ${file.name} in its folder`));
  expect(core.asked).toEqual([`reveal ${file.name}`]);
  await user.click(button(/^budget-draft\.xlsx/));
  screen.getByText(/It may be deleted, skipped, or outside your folders/);
  const name = screen.getByRole("textbox", { name: "Name, or part of a name" });
  await user.clear(name);
  await user.type(name, "holiday");
  await user.click(button("Look"));
  await screen.findByRole("heading", { name: "Nothing noticed about “holiday”" });
  // The same question has the same answer.
  expect(button("Look")).toHaveProperty("disabled", true);
});

test("a search for a lost file goes on when the person leaves, and its answer waits", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], files: 5, settings: quiet });
  const answers: (() => void)[] = [];
  core.findFormerPlaces = (name) =>
    new Promise((resolve) => {
      answers.push(() => resolve([{ name: `${name}.xlsx`, displayFolder: DOCUMENTS, noticedMs: Date.now(), now: "notListed", files: [] }]));
    });
  const user = await open(core);
  await user.type(screen.getByRole("textbox", { name: "Search files by name or folder" }), "budget");
  await user.click(await screen.findByRole("button", { name: "Where did my file go?" }));
  expect(await screen.findByRole("button", { name: "Looking…" })).toHaveProperty("disabled", true);
  await user.click(rail().getByRole("button", { name: "Storage" }));
  button("Looking for “budget”…");
  answers[0]?.();
  await user.click(await screen.findByRole("button", { name: "1 old place noticed for “budget”" }));
  await screen.findByRole("heading", { name: "budget.xlsx" });
  expect(screen.getByRole("textbox", { name: "Name, or part of a name" })).toHaveProperty("value", "budget");
  await waitFor(() => expect(screen.queryByRole("button", { name: /old place noticed/ })).toBeNull());
  await user.click(rail().getByRole("button", { name: "Storage" }));
  await user.click(rail().getByRole("button", { name: "Files" }));
  await screen.findByRole("heading", { name: "budget.xlsx" });
});

test("a folder is watched after the person switched it on, and that can be paused", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], files: 5, settings: quiet });
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Settings" }));
  await user.click(button("Folders and scans"));
  await user.click(button(/^Manage/));
  const watch = await screen.findByRole("switch", { name: "Watch for changes" });
  expect(watch).toHaveProperty("checked", false);
  await user.click(watch);
  await waitFor(() => expect(core.roots[0]?.watched).toBe(true));
  await expectAccessible();
  await user.click(button("Done"));
  await screen.findByText(/Watched for changes/);
  screen.getByText("Watched folders");
  await expectAccessible();
});

test("without the organiser nothing about it is shown", async () => {
  const user = await open(new SampleCore({ folders: [DOWNLOADS], settings: { ...quiet, "general.lastScreen": "organise", "general.startScreen": "last" } }));
  expect(rail().queryByRole("button", { name: "Organise" })).toBeNull();
  screen.getByRole("heading", { name: "Overview" });
  await user.click(rail().getByRole("button", { name: "Activity" }));
  expect(screen.queryByRole("radio", { name: "Changes" })).toBeNull();
});

function assistant(settings: Record<string, string> = {}) {
  const core = new SampleCore({
    folders: [DOCUMENTS, DOWNLOADS],
    files: 12,
    settings: { ...quiet, "assistant.on": "on", "assistant.suggestChanges": "ask", ...settings },
  });
  core.organise = true;
  core.giveAi("Gemma 4 E2B");
  return core;
}

test("a suggested name and tags are only kept after the person agreed", async () => {
  const core = assistant();
  core.write("Invoice-0412-Harbour-Print.pdf", "Invoice of Acme.");
  const file = core.files.find(({ name }) => name === "Invoice-0412-Harbour-Print.pdf")!;
  core.outcome = () => ({
    kind: "suggestion",
    file,
    category: "invoice",
    tags: ["acme", "water"],
    name: "Invoice Acme 2025-08.pdf",
    confidence: "high",
    reason: "The text contains “Invoice”.",
  });
  const user = await open(core);
  await user.type(screen.getByRole("textbox", { name: "Search files by name or folder" }), "Invoice-0412");
  await user.click(await screen.findByText("Invoice-0412-Harbour-Print.pdf"));
  await user.click(await screen.findByRole("button", { name: "Suggest a name and tags" }));
  await screen.findByText("The text contains “Invoice”.", undefined, { timeout: 4000 });
  await expectAccessible();
  await user.click(screen.getByRole("checkbox", { name: "Tag: water" }));
  await user.click(button("Check the new name"));
  await screen.findByText("Invoice-0412-Harbour-Print.pdf → Invoice Acme 2025-08.pdf");
  expect(core.changes).toEqual([]);
  expect((await core.getFile(file.id)).groups).toEqual([]);
  await user.click(button("Rename and add tags"));
  await waitFor(() => expect(core.changes[0]?.by).toBe("suggested"));
  expect((await core.getFile(file.id)).groups.map(({ name }) => name)).toEqual(["acme"]);
});

test("suggested folders can get other names, and nothing moves before the person approves", async () => {
  const core = assistant();
  core.outcome = () => ({
    kind: "folders",
    folders: [{ number: 0, name: "Bills", path: "Bills", exists: false, files: 1 }],
    plan: core.makePlan(DOCUMENTS, [
      { number: 0, name: "a.pdf", folder: "", newFolder: "Bills", newName: "a.pdf", renamed: false, problem: null },
    ]),
    reasons: [{ matched: "category", word: "invoice", date: null }],
    left: [{ name: "tool.exe", why: "keeps_place" }],
    read: 1,
    more: false,
  });
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Organise" }));
  await user.click(screen.getByRole("radio", { name: "Suggest folders" }));
  await user.type(await screen.findByRole("textbox", { name: "How to sort it" }), "by kind");
  await expectAccessible();
  await user.click(button("Suggest folders"));
  await screen.findByRole("heading", { name: "Suggested folders" }, { timeout: 4000 });
  expect(core.tasks).toMatchObject([{ kind: "folders", request: "by kind", read: true }]);
  screen.getByText("Looks like: invoice");
  screen.getByText("tool.exe, of a type that keeps its place");
  await expectAccessible();
  const name = screen.getByRole("textbox", { name: "Name of the folder Bills" });
  await user.clear(name);
  await user.type(name, "a/b");
  await user.click(button("Rename"));
  await screen.findByText("A folder cannot have this name.");
  await user.clear(screen.getByRole("textbox", { name: "Name of the folder Bills" }));
  await user.type(screen.getByRole("textbox", { name: "Name of the folder Bills" }), "Invoices");
  await user.click(button("Rename"));
  await screen.findByRole("textbox", { name: "Name of the folder Invoices" });
  expect(core.changes).toEqual([]);
  await user.click(button("Move 1 file"));
  await screen.findByRole("heading", { name: "1 file moved" });
  expect((await core.listChangeItems(core.changes[0]!.id)).items[0]?.to).toBe("Invoices/a.pdf");
});

test("a request leads to a search, a question or a plan, and a question can stay in one folder", async () => {
  const core = assistant();
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Ask" }));
  await user.click(button("Folder to look in: All folders"));
  await user.click(screen.getByRole("menuitemradio", { name: DOWNLOADS }));
  await user.type(screen.getByRole("textbox", { name: "Your question" }), "How much?");
  await user.click(button("Get answer"));
  await waitFor(() => expect(core.askedIn).toBe(core.roots[1]!.id));
  await user.click(button("What to do: Answer a question"));
  await user.click(screen.getByRole("menuitemradio", { name: "Do something" }));
  await expectAccessible();

  core.outcome = () => ({ kind: "nothing", why: "change_not_asked" });
  await user.type(screen.getByRole("textbox", { name: "Your request" }), "Hm");
  await user.click(button("Go"));
  await screen.findByText(/did not clearly ask for it/, undefined, { timeout: 4000 });

  core.outcome = () => ({
    kind: "changes",
    plan: core.makePlan(DOCUMENTS, [
      { number: 0, name: "lease.pdf", folder: "", newFolder: "", newName: "Lease.pdf", renamed: false, problem: null },
    ]),
    newFolder: null,
    needed: false,
  });
  await user.type(screen.getByRole("textbox", { name: "Your request" }), "Tidy the names");
  await user.click(button("Go"));
  await screen.findByRole("heading", { name: "What would change" }, { timeout: 4000 });
  expect(core.changes).toEqual([]);
  await user.click(button("Cancel"));

  core.outcome = () => ({ kind: "findText", text: "lease" });
  await user.type(screen.getByRole("textbox", { name: "Your request" }), "Find lease");
  await user.click(button("Go"));
  await user.click(await screen.findByRole("button", { name: "Show results" }, { timeout: 4000 }));
  expect(screen.getByRole("textbox", { name: "Search files by name or folder" })).toHaveProperty("value", "lease");
}, 15_000);

const questionBox = () => screen.getByRole("textbox", { name: "Your question" });

test("a found file is chosen in the chat, and then it is opened, asked about and moved", async () => {
  const core = assistant();
  core.organise = true;
  core.settings["assistant.suggestChanges"] = "ask";
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: /^Ask/ }));
  const [first, second] = core.files;
  const found = (file: typeof first) => ({ file: file!, day: null, meaning: null, line: "" });
  core.reply = { state: "answered", statements: [{ text: "I found 2 files for “.env”.", sources: [] }], files: [found(first), found(second)] };
  await user.type(questionBox(), "Can you find a file named .env?");
  await user.click(button("Get answer"));
  await user.click(await screen.findByRole("button", { name: `Choose ${second!.name}` }, { timeout: 4000 }));
  await screen.findByText(`What do you want to do with ${second!.name}?`);
  await expectAccessible();

  // Without the mouse, the cursor is already in the box.
  expect(document.activeElement).toBe(questionBox());
  await user.keyboard("Open it{Enter}");
  await waitFor(() => expect(core.opened).toContain(second!.id));

  core.reply = { state: "answered", statements: [{ text: "It is 12.", sources: [] }], files: [found(second)] };
  await user.type(questionBox(), "What is the total?{Enter}");
  await waitFor(() => expect(core.askedAbout).toBe(second!.id));
  await screen.findByText("It is 12.", undefined, { timeout: 4000 });

  core.outcome = () => ({ kind: "nothing", why: "unclear_change" });
  await user.type(questionBox(), "Move it to ENV{Enter}");
  await screen.findByText(/did not understand which file/, undefined, { timeout: 4000 });
  expect(core.tasks.at(-1)).toEqual({ kind: "request", text: "Move it to ENV", aboutId: second!.id });
  await user.click(button(`Take ${second!.name} out`));
  await user.type(screen.getByRole("textbox", { name: "Your request" }), "Move it to ENV{Enter}");
  await waitFor(() => expect(core.tasks.at(-1)).toEqual({ kind: "request", text: "Move it to ENV" }));
}, 20_000);

test("a change asked for as a question is a request, and the person chooses between several files", async () => {
  const core = assistant();
  core.organise = true;
  core.settings["assistant.suggestChanges"] = "ask";
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: /^Ask/ }));
  const [first, second] = core.files;
  core.outcome = (task) => {
    if (task.kind !== "request") return { kind: "nothing", why: "no_tool" };
    if (!task.fileIds) return { kind: "which", files: [first!, second!], folders: [], more: false };
    if (!task.folderId) return { kind: "which", files: [], folders: [{ id: 7, path: "D:\\Documents\\ENV" }, { id: 8, path: "D:\\Old\\ENV" }], more: false };
    const item = { number: 0, name: second!.name, folder: "", newFolder: "ENV", newName: second!.name, renamed: false, problem: null };
    return { kind: "changes", plan: core.makePlan(DOCUMENTS, [item]), newFolder: "ENV", needed: true };
  };
  await user.type(screen.getByRole("textbox", { name: "Your question" }), "Can you move the .env to ENV?");
  await user.click(button("Get answer"));
  await screen.findByText(/Which one do you mean/, undefined, { timeout: 4000 });
  await expectAccessible();
  await user.click(screen.getByRole("button", { name: new RegExp(`^${second!.name.replaceAll(".", "\\.")}`) }));
  await user.click(await screen.findByRole("button", { name: "D:\\Documents\\ENV" }, { timeout: 4000 }));
  await screen.findByRole("heading", { name: "What would change" }, { timeout: 4000 });
  expect(core.tasks.at(-1)).toEqual({ kind: "request", text: "Can you move the .env to ENV?", fileIds: [second!.id], folderId: 7 });
  screen.getByText("A new folder named “ENV” will be made.");
  screen.getByText(/may look for this file/);
  expect(core.changes).toEqual([]);
  await expectAccessible();
}, 15_000);

test("a summary says what it covers, and a failure says why", async () => {
  const core = assistant();
  core.write("notes.md", "The rent is 18,500 rupees.");
  const file = core.files.find(({ name }) => name === "notes.md")!;
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Ask" }));
  await user.click(button("What to do: Answer a question"));
  await user.click(screen.getByRole("menuitemradio", { name: "Summarise a folder" }));
  await user.click(await screen.findByRole("button", { name: "Summarise" }));
  await screen.findByText("The model took too long.", undefined, { timeout: 4000 });
  core.outcome = () => ({
    kind: "summary",
    title: DOCUMENTS,
    points: [{ text: "The rent is 18,500 rupees.", source: 1 }],
    sources: [
      {
        number: 1,
        passageId: 1,
        file,
        place: { kind: "lines", number: 1, label: null, confidence: null, inside: null },
        quote: "The rent is 18,500 rupees.",
      },
    ],
    read: 2,
    total: 9,
    more: false,
    heldBack: 1,
  });
  await user.click(button("Summarise another folder"));
  await user.click(button("Summarise"));
  await screen.findByText("This covers only a part: 2 of 9 parts of the text.", undefined, { timeout: 4000 });
  screen.getByText(/1 point left out/);
  await expectAccessible();
});

test("a rule in the person's own words only fills in the form", async () => {
  const core = assistant();
  core.outcome = () => ({
    kind: "rule",
    rule: {
      choices: {
        name: "New PDF files",
        folder: core.roots[1]!.id,
        below: false,
        changed: false,
        types: ["pdf"],
        nameWords: [],
        textWords: [],
        largerThan: null,
        smallerThan: null,
        action: { kind: "move", to: "Papers" },
      },
      text: "",
      doubts: ["Rules look at new files, not at a time such as “friday”."],
    },
  });
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Organise" }));
  await user.click(screen.getByRole("radio", { name: "Rules" }));
  await user.click(await screen.findByRole("button", { name: "New rule" }));
  await user.type(screen.getByRole("textbox", { name: "The rule in your own words" }), "pdf to Papers every Friday");
  await user.click(button("Fill in the form"));
  await screen.findByText(/not at a time such as/, undefined, { timeout: 4000 });
  expect(screen.getByRole("textbox", { name: "File types" })).toHaveProperty("value", "pdf");
  await expectAccessible();
  expect(core.rules).toEqual([]);
  await user.click(button("Save, turned off"));
  await screen.findByRole("switch", { name: "Use New PDF files" });
  expect(core.rules[0]?.on).toBe(false);
});

test("code is searched by name and comment, and a project is explained with its sources", async () => {
  const core = assistant();
  core.write("notes.md", "Reads the settings.");
  const file = core.files.find(({ name }) => name === "notes.md")!;
  core.code = {
    projects: [
      { folderId: 7, name: "lamp", displayPath: "C:\\lamp", madeFor: ["rust"], files: 5, codeFiles: 2, configs: 1, inside: null },
    ],
    outlined: 2,
    waiting: 1,
    cut: false,
  };
  core.configs = [{ file, what: "environment" }];
  core.codeHits = [
    { file, what: "struct", text: "LampConfig", inside: "settings", line: 8 },
    { file, what: "comment", text: "How <b>bright</b>", inside: null, line: 7 },
  ];
  core.outcome = () => ({ kind: "summary", title: "lamp", points: [], sources: [], read: 1, total: 1, more: false, heldBack: 2 });
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Knowledge" }));
  await user.click(await screen.findByRole("radio", { name: "Code" }));
  await screen.findByText(/1 file will follow after the next scan/);
  await user.type(screen.getByRole("searchbox", { name: "Search code" }), "lampconfig");
  await screen.findByText("Line 8: struct LampConfig, in settings");
  await expectAccessible();
  await user.selectOptions(screen.getByRole("combobox", { name: "Project to search in" }), "7");
  await user.click(screen.getByRole("radio", { name: "Comments" }));
  await screen.findByText("Line 7: How <b>bright</b>");
  expect(core.codeAsked.at(-1)).toEqual(["lampconfig", "comments", 7]);
  await user.click(button("Settings files of lamp"));
  await screen.findByText("May hold passwords or keys");
  await expectAccessible();
  await user.keyboard("{Escape}");
  await user.click(button("Explain lamp"));
  await screen.findByText(/so there is no summary/, undefined, { timeout: 4000 });
  expect(core.tasks.at(-1)).toEqual({ kind: "explain", folderId: 7 });
  await expectAccessible();
});

test("the graph shows why things are connected, and any box can go in the middle", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], files: 12, settings: quiet });
  core.write("notes.md", "Rent for Harbour Print is due on 5 March 2099.");
  const file = core.files.find(({ name }) => name === "notes.md")!;
  const evidence = { file, line: "Rent for Harbour Print is due on 5 March 2099." };
  const name = { kind: "name", of: "organisation", key: "harbour print" } as const;
  const date = { kind: "date", fileId: file.id, key: "9007199254740993" } as const;
  core.entities = { items: [{ key: "harbour print", name: "Harbour Print", sure: true, files: 1 }], total: 1, cut: false };
  const nodes = [
    { point: name, label: "Harbour Print", step: 0 },
    { point: { kind: "file", fileId: file.id } as const, label: "notes.md", step: 1 },
    { point: date, label: "2099-03-05 due", step: 2 },
  ];
  const edges = [
    { one: 0, other: 1, evidence, sure: true },
    { one: 1, other: 2, evidence, sure: false },
  ];
  core.graphs = [
    { nodes, edges, cut: true },
    { nodes: [{ ...nodes[2]!, step: 0 }], edges: [], cut: false },
  ];
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Knowledge" }));
  await user.click(await screen.findByRole("radio", { name: "Graph" }));
  await user.click((await screen.findAllByRole("button", { name: "Harbour Print" }))[0]!);
  await screen.findByRole("heading", { name: "Why connected: Harbour Print" });
  screen.getByText(evidence.line);
  screen.getByText(/more than fits here/);
  await expectAccessible();
  await user.click(button("5 March 2099 due"));
  screen.getByText("Not sure: the rules can mistake this.");
  await user.click(button("Put in the middle"));
  await waitFor(() => expect(core.middles.at(-1)).toEqual(date));
  await user.click(await screen.findByRole("button", { name: "Start with something else" }));
  await screen.findByRole("heading", { name: "Start with" });
  await expectAccessible();
});

test("without its programs, nothing about AI is shown", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  core.write("notes.md", "Text.");
  const user = await open(core);
  expect(rail().queryByRole("button", { name: "Ask" })).toBeNull();
  await user.click(rail().getByRole("button", { name: "Settings" }));
  expect(screen.queryByRole("button", { name: "AI" })).toBeNull();
  await user.click(rail().getByRole("button", { name: "Files" }));
  expect(screen.queryByRole("radio", { name: "By meaning" })).toBeNull();
});

test("a model file is added after the person saw what it is, and search by meaning uses it", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  core.giveAi();
  core.write("notes.md", "The lift is closed for repair.");
  core.meanings.set("elevator", "lift");
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Settings" }));
  await user.click(button("AI"));
  expect(screen.getAllByRole("button", { name: /^Download / })).toHaveLength(3);
  await user.click(screen.getByRole("switch", { name: "Search by meaning" }));
  await screen.findByText("A model for search is missing");
  await expectAccessible();
  await user.click(button("Add a file you already have…"));
  const dialog = await screen.findByRole("dialog");
  expect(dialog.textContent).toContain("ai-models");
  expect(core.ai?.adding).toEqual([]);
  await user.click(button("Add model"));
  await screen.findByRole("progressbar", { name: "Copying nomic-embed-text-v2-moe" });
  await screen.findByText("1 of 1 document ready", undefined, { timeout: 5000 });
  expect(screen.getAllByText("Added")).toHaveLength(1);
  await user.type(screen.getByRole("textbox", { name: "Search files by name or folder" }), "elevator");
  await user.click(screen.getByRole("radio", { name: "By meaning" }));
  const places = await screen.findByRole("listbox", { name: "Places inside files" });
  expect(places.textContent).toContain("The lift is closed for repair.");
  await expectAccessible();
  await user.click(rail().getByRole("button", { name: "Settings" }));
  await user.click(button("Remove nomic-embed-text-v2-moe"));
  await user.click(button("Remove model"));
  await waitFor(() => expect(core.ai?.models.some((model) => model.here)).toBe(false));
  await user.click(rail().getByRole("button", { name: "Files" }));
  await screen.findByText("Search by meaning is not ready");
});

test("a model is downloaded only after the person agreed, and a stopped download goes on", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  core.giveAi();
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Settings" }));
  await user.click(button("AI"));
  await expectAccessible();
  await user.click(button("Download Gemma 4 E2B"));
  const dialog = await screen.findByRole("dialog");
  expect(dialog.textContent).toContain("Hugging Face");
  expect(dialog.textContent).toContain("Apache-2.0");
  expect(core.ai?.adding).toEqual([]);
  await user.click(button("Download"));
  await user.click(await screen.findByRole("button", { name: "Stop Gemma 4 E2B" }));
  await user.click(await screen.findByRole("button", { name: "Resume Gemma 4 E2B" }));
  await user.click(button("Download"));
  await screen.findByText("Added", undefined, { timeout: 5000 });
});

test("several models are downloaded at once, and every screen shows how far they are", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  core.giveAi();
  core.addVoice([]);
  core.addedShare = 0.0001;
  const user = await open(core);
  expect(screen.queryByTitle(/^Downloading /)).toBeNull();
  await user.click(rail().getByRole("button", { name: "Settings" }));
  await user.click(button("AI"));
  for (const name of ["Gemma 4 E2B", "Qwen3.5 4B"]) {
    // oxlint-disable no-await-in-loop -- a person presses them one after the other
    await user.click(button(`Download ${name}`));
    await user.click(button("Download"));
    await screen.findByRole("button", { name: `Stop ${name}` });
    // oxlint-enable no-await-in-loop
  }
  await user.click(button("Voice"));
  await user.click(button("Download Whisper base"));
  await user.click(button("Download"));
  await user.click(rail().getByRole("button", { name: "Overview" }));
  const gemma = core.ai?.adding[0];
  if (!gemma) throw new Error("nothing is downloaded");
  gemma.done = gemma.total * 0.42;
  const indicator = await screen.findByRole("button", { name: /gemma-4-E2B-it-qat-UD-Q4_K_XL\.gguf 42% \+2/ }, { timeout: 3000 });
  await expectAccessible();
  await user.click(indicator);
  const list = within(screen.getByRole("region", { name: "Downloads" }));
  expect(list.getAllByRole("progressbar")).toHaveLength(3);
  await expectAccessible();
  // One is paused and the others go on.
  await user.click(list.getByRole("button", { name: "Pause Qwen3.5-4B-Q4_K_M.gguf" }));
  await waitFor(() => expect(list.getAllByRole("progressbar")).toHaveLength(2));
  await user.click(list.getByRole("button", { name: "Pause whisper-base-en.onnx" }));
  expect(core.ai?.adding.map(({ name }) => name)).toEqual(["Gemma 4 E2B"]);
  expect(core.voice?.adding).toEqual([]);
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("region", { name: "Downloads" })).toBeNull();
  // The end of a download is told on any screen, and the indicator leaves.
  gemma.done = gemma.total;
  await screen.findByText("Gemma 4 E2B was added.", undefined, { timeout: 3000 });
  expect(screen.queryByTitle(/\.gguf/)).toBeNull();
});

test("a download that failed says so on any screen, and can be tried again", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  core.giveAi();
  core.addedShare = 0;
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Settings" }));
  await user.click(button("AI"));
  await user.click(button("Download Gemma 4 E2B"));
  await user.click(button("Download"));
  await screen.findByRole("button", { name: "Stop Gemma 4 E2B" });
  await user.click(rail().getByRole("button", { name: "Files" }));
  if (core.ai) Object.assign(core.ai, { adding: [], problems: [{ id: "Gemma 4 E2B", name: "Gemma 4 E2B", text: "The download stopped." }] });
  await screen.findByText("Gemma 4 E2B was not added. The download stopped.", undefined, { timeout: 3000 });
  await user.click(rail().getByRole("button", { name: "Settings" }));
  await user.click(button("AI"));
  screen.getByText("Gemma 4 E2B was not added");
  expect(button("Download Gemma 4 E2B").hasAttribute("disabled")).toBe(false);
});

function withQuestions(...models: string[]) {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  core.giveAi(...models);
  const [file] = core.files;
  if (!file) throw new Error("no file");
  return { core, file, place: { kind: "page", number: 2, label: null, confidence: null, inside: null } as const };
}

test("asking is off at first, and an answer is always shown with its sources", async () => {
  const { core, file, place } = withQuestions("Gemma 4 E2B");
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Ask" }));
  await user.click(button("Switch on"));
  expect(core.settings["assistant.on"]).toBe("on");
  core.reply = {
    state: "answered",
    statements: [{ text: "It costs <b>40</b> euros.", sources: [1] }],
    sources: [{ number: 1, passageId: 7, file, place, quote: "The price is 40 euros." }],
  };
  await user.type(screen.getByRole("textbox", { name: "Your question" }), "What does it cost?{Enter}");
  await screen.findByText(/^Searching your files/);
  expect(button("Stop")).toBeTruthy();
  const quote = await screen.findByText("The price is 40 euros.", undefined, { timeout: 3000 });
  expect(quote.closest(".line")?.textContent).toContain("Page 2");
  // Text of a model is never read as HTML.
  screen.getByText(/It costs <b>40<\/b> euros\./);
  await expectAccessible();
  await user.click(button(`Open ${file.name}`));
  expect(core.asked).toHaveLength(1);
  // It is still there after a look at another screen, until it is cleared.
  await user.click(rail().getByRole("button", { name: "Overview" }));
  await user.click(rail().getByRole("button", { name: "Ask" }));
  await screen.findByText("The price is 40 euros.");
  await user.click(button("New conversation"));
  expect(core.question).toBeNull();
  expect(screen.queryByText("The price is 40 euros.")).toBeNull();
});

test("without enough evidence the app says so and names the closest documents", async () => {
  const { core, file, place } = withQuestions("Gemma 4 E2B");
  core.settings["assistant.on"] = "on";
  core.reply = { state: "notEnough", why: "words_not_in_passage", closest: [{ passageId: 7, file, place, quote: "The red team played on Sunday." }] };
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Ask" }));
  await user.type(screen.getByRole("textbox", { name: "Your question" }), "Who won?{Enter}");
  await screen.findByText("Your documents do not hold enough to answer this.", undefined, { timeout: 3000 });
  screen.getByText(/so it is not shown/);
  screen.getByText("The red team played on Sunday.");
  expect(button(`Open ${file.name}`)).toBeTruthy();
  await expectAccessible();
  core.reply = { state: "failed", problem: "The model did not start." };
  await user.type(screen.getByRole("textbox", { name: "Your question" }), "Who won?{Enter}");
  await screen.findByText("The model did not start.", undefined, { timeout: 3000 });
});

test("a question about Neofile gets its answer alone, without sources", async () => {
  const { core } = withQuestions("Gemma 4 E2B");
  core.settings["assistant.on"] = "on";
  core.reply = { state: "answered", about: true, model: null, statements: [{ text: "Neofile was built by people.", sources: [] }] };
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Ask" }));
  await user.type(screen.getByRole("textbox", { name: "Your question" }), "Who built you?{Enter}");
  await screen.findByText("Neofile was built by people.", undefined, { timeout: 3000 });
  expect(screen.queryByText("From your documents")).toBeNull();
  expect(screen.queryByText(/It can be wrong/)).toBeNull();
  await expectAccessible();
});

test("a name that is nearly right is offered when nothing matches", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS] });
  core.close = [core.files[0]!];
  const user = await open(core);
  await user.type(screen.getByPlaceholderText(/^Search files/), "zzzz dot qq");
  await screen.findByRole("heading", { name: "Did you mean this file?" }, { timeout: 3000 });
  screen.getByRole("button", { name: `Open ${core.files[0]!.name}` });
  await expectAccessible();
});

test("a question that is not about the files is refused", async () => {
  const { core } = withQuestions("Gemma 4 E2B");
  core.settings["assistant.on"] = "on";
  core.reply = { state: "notEnough", why: "nothing_found" };
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Ask" }));
  await user.type(screen.getByRole("textbox", { name: "Your question" }), "Capital of France?{Enter}");
  await screen.findByText(/I can help with your files only/, undefined, { timeout: 3000 });
  await expectAccessible();
});

test("Stop ends the question at once and says so", async () => {
  const { core, file, place } = withQuestions("Gemma 4 E2B");
  core.settings["assistant.on"] = "on";
  core.reply = { state: "answered", statements: [{ text: "Never shown.", sources: [1] }], sources: [{ number: 1, passageId: 7, file, place, quote: "x" }] };
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Ask" }));
  await user.type(screen.getByRole("textbox", { name: "Your question" }), "What does it cost?{Enter}");
  await user.click(await screen.findByRole("button", { name: "Stop" }));
  await screen.findByText("Response stopped");
  expect(core.question).toBeNull();
  expect(screen.queryByRole("button", { name: "Stop" })).toBeNull();
  await new Promise((done) => setTimeout(done, 900));
  expect(screen.queryByText(/Never shown/)).toBeNull();
  await user.click(button("Ask again"));
  await screen.findByRole("button", { name: "Stop" });
});

test("asking needs a model for answers, not one for search", async () => {
  const { core } = withQuestions("nomic-embed-text-v2-moe");
  core.settings["assistant.on"] = "on";
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Ask" }));
  await user.click(button("Open AI settings"));
  screen.getByRole("heading", { name: "Models" });
});

const map = () => within(screen.getByRole("group", { name: "Space map, largest first" }));
const dialog = () => within(screen.getByRole("dialog"));

test("the space map opens types and folders, is used with the keyboard, and has a table", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS, DOWNLOADS], settings: quiet });
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Storage" }));
  await user.click(screen.getByRole("radio", { name: "Map" }));
  await screen.findByRole("group", { name: "Space map, largest first" });
  const boxes = map().getAllByRole("button");
  await expectAccessible();
  // One stop for Tab, then the arrows.
  expect(boxes.filter(({ tabIndex }) => tabIndex === 0)).toEqual([boxes[0]]);
  boxes[0]?.focus();
  await user.keyboard("{ArrowRight}");
  expect(document.activeElement).toBe(boxes[1]);
  await user.keyboard("{End}{ArrowDown}");
  expect(document.activeElement).toBe(boxes.at(-1));
  await user.keyboard("{Home}{ArrowUp}{Enter}");
  await screen.findByRole("button", { name: "Back" });
  const files = await waitFor(() => map().getAllByRole("button", { name: /^Show in folder: / }));
  expect(document.activeElement).toBe(files[0]);
  // What is too small for a box is there, but can't be opened.
  map().getByText("Everything else");
  await user.keyboard("{Enter}");
  expect(core.asked).toHaveLength(1);
  await user.keyboard("{Backspace}");
  await user.click(await screen.findByRole("radio", { name: "By folder" }));
  await user.click(screen.getByRole("radio", { name: "Table" }));
  await user.click(await screen.findByRole("button", { name: DOCUMENTS }));
  await screen.findByRole("heading", { name: DOCUMENTS });
  screen.getByText(/in 40 files\./);
  screen.getByRole("columnheader", { name: "Not changed for a year" });
  await expectAccessible();
  expect(screen.queryByRole("button", { name: /delete|clean|remove/i })).toBeNull();
});

test("the storage history shows what was measured, and can be deleted", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: allSettings({ "scan.onOpen": "off", "general.formats": "fixed" }) });
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Storage" }));
  await user.click(screen.getByRole("radio", { name: "History" }));
  await screen.findByText("Nothing measured yet");
  await user.click(screen.getByRole("radio", { name: "By type" }));
  core.history = {
    months: [
      { year: 2026, month: 1, files: 10, bytes: 1024 ** 3, complete: false },
      { year: 2026, month: 2, files: 12, bytes: 2 * 1024 ** 3, complete: true },
    ],
    folders: [
      { displayPath: DOCUMENTS, fromMs: Date.UTC(2026, 0, 10), toMs: Date.UTC(2026, 1, 9), files: -2, bytes: 1024 ** 3, most: ["videos", 1024 ** 3] },
    ],
  };
  await user.click(screen.getByRole("radio", { name: "History" }));
  await screen.findAllByText("Feb 2026");
  screen.getByText(/^Not every folder was scanned in Jan 2026,/);
  screen.getByText("10 Jan 2026 to 09 Feb 2026. −2 files. Videos changed the most: +1.0 GB");
  await expectAccessible();
  await user.click(button("Delete history"));
  await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Delete history" }));
  await screen.findByText("Nothing measured yet");
  expect(core.files).toHaveLength(40);
});

test("suggestions list files to look at and offer nothing that changes them", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Storage" }));
  await user.click(screen.getByRole("radio", { name: "Suggestions" }));
  await screen.findByText("Nothing to suggest");
  await user.click(screen.getByRole("radio", { name: "By type" }));
  const entries = core.files.slice(0, 3).map(core.entry);
  core.suggest({ kind: "downloads" }, "Review your Downloads folder", "Files that have not changed for 90 days.", entries);
  core.suggest({ kind: "extraCopies" }, "Extra copies", "Groups of files with the same contents: 1.", entries.slice(0, 1));
  const folder = { id: 1, name: "New folder", displayFolder: DOCUMENTS, files: 4, bytes: 10, modifiedMs: 0 };
  core.suggest({ kind: "archive" }, "Archive candidates", "Folders in which nothing has changed for two years.", [folder]);
  await user.click(screen.getByRole("radio", { name: "Suggestions" }));
  await user.click(await screen.findByRole("button", { name: "Review: Review your Downloads folder" }));
  await user.click(await screen.findByRole("button", { name: "Show more" }));
  await user.click(await screen.findByRole("button", { name: `Show ${entries[2]?.name}` }));
  await expectAccessible();
  await user.click(button("Review: Archive candidates"));
  await user.click(await screen.findByRole("button", { name: "Show New folder" }));
  expect(core.asked).toEqual([`reveal ${entries[2]?.name}`, "reveal D:\\Documents\\New folder"]);
  expect(screen.queryByRole("button", { name: /delete|clean|remove|move/i })).toBeNull();
  await user.click(button("Review extra copies"));
  expect(screen.getByRole("radio", { name: "Duplicates" })).toHaveProperty("checked", true);
});

test("data is exported with what was chosen, says it is not encrypted, and can be cancelled", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  core.write("notes.md", "Text.");
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Privacy" }));
  await user.click(button("Export data"));
  dialog().getByText(/not encrypted/);
  const all = { files: true, text: false, activity: true, marks: true, settings: true };
  expect(dialog().getByRole("switch", { name: "Text of documents" })).toHaveProperty("checked", false);
  await user.click(dialog().getByRole("switch", { name: "Settings" }));
  await expectAccessible();
  await user.click(dialog().getByRole("button", { name: "Choose where to save" }));
  await screen.findByText("The export was saved.");
  expect(core.exports).toEqual([{ ...all, settings: false }]);

  await user.click(rail().getByRole("button", { name: "Activity" }));
  core.slowExport = true;
  await user.click(button("Export log"));
  await user.click(dialog().getByRole("button", { name: "Choose where to save" }));
  dialog().getByRole("progressbar");
  await user.click(dialog().getByRole("button", { name: "Cancel" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  const none = { files: false, text: false, marks: false, settings: false };
  expect(core.exports.slice(1)).toEqual([{ ...none, activity: true }, "cancelled"]);

  await user.click(button("Export log"));
  await user.click(dialog().getByRole("switch", { name: "Activity" }));
  expect(dialog().getByRole("button", { name: "Choose where to save" })).toHaveProperty("disabled", true);
});

test("a report is made from a collection, with a choice of parts and format", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: quiet });
  await core.addGroup("collection", "Tax 2025");
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Collections" }));
  await user.click(await screen.findByRole("button", { name: /^Tax 2025/ }));
  await user.click(await screen.findByRole("button", { name: "Export report" }));
  const report = dialog();
  await user.click(report.getByRole("switch", { name: "Your notes" }));
  await user.click(report.getByRole("radio", { name: "Markdown" }));
  await expectAccessible();
  await user.click(report.getByRole("button", { name: "Choose where to save" }));
  await screen.findByText("The report was saved.");
  expect(core.exports).toEqual([{ report: "Tax 2025", files: true, notes: false, format: "markdown" }]);

  // Letters that a PDF cannot show are named, not lost in silence.
  await user.click(await screen.findByRole("button", { name: "Export report" }));
  await user.click(dialog().getByRole("radio", { name: "PDF" }));
  await user.click(dialog().getByRole("button", { name: "Choose where to save" }));
  await screen.findByText(/2 letters could not be written in a PDF/);
});

test("recent files show what was opened and leave private folders out", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS, DOWNLOADS], files: 20, scanned: true, settings: quiet });
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Files" }));
  await screen.findByRole("grid");
  await user.click(button("Recent"));
  await screen.findByRole("heading", { name: "Recent files" });
  const today = within(await screen.findByRole("region", { name: "Today" }));
  today.getByText("35 more files");
  const name = core.files[0]!.name;
  await user.click(today.getAllByRole("button", { name: `Open ${name}` })[0]!);
  expect(core.opened).toEqual([core.files[0]!.id]);
  await expectAccessible();

  await user.click(button("Choose what is shown"));
  await user.click(button("Clear the list of opened files"));
  await waitFor(() => expect(core.opened).toEqual([]));
  await user.click(button("Add private folder"));
  await user.click(await screen.findByRole("button", { name: `Remove ${DOCUMENTS} from private folders` }));
  await waitFor(() => expect(core.privateFolders).toEqual([]));
  await user.click(screen.getByRole("switch", { name: "Remember files I open" }));
  expect(core.settings["privacy.rememberOpened"]).toBe("off");
  expect(button("Clear the list of opened files")).toHaveProperty("disabled", true);
  await expectAccessible();
});

test("a schedule is chosen, paused and resumed, and its scans show up by themselves", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], files: 20, scanned: true, settings: quiet });
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Settings" }));
  await user.click(button("Folders and scans"));
  expect(screen.queryByText("Next scan")).toBeNull();
  const kind = screen.getByRole("combobox", { name: "How often to scan" });
  await user.selectOptions(kind, "Every few hours");
  await user.selectOptions(screen.getByRole("combobox", { name: "Hours between scans" }), "2 hours");
  expect(core.settings["scan.schedule"]).toBe("hours:2");
  await user.selectOptions(kind, "Every week");
  await user.selectOptions(screen.getByRole("combobox", { name: "Day of the scan" }), "Friday");
  fireEvent.change(screen.getByLabelText("Time of the scan"), { target: { value: "09:30" } });
  expect(core.settings["scan.schedule"]).toBe("week:4:09:30");
  await user.selectOptions(kind, "Every day");
  fireEvent.change(screen.getByLabelText("Time of the scan"), { target: { value: "08:00" } });
  expect(core.settings["scan.schedule"]).toBe("day:08:00");
  await expectAccessible();

  await user.click(button("Pause"));
  await screen.findByText("Paused until you resume");
  await user.click(button("Resume"));
  await screen.findByRole("button", { name: "Pause for a day" });

  core.startBySchedule(core.roots[0]!);
  await user.click(rail().getByRole("button", { name: "Activity" }));
  await screen.findByText(/Started by the schedule/, undefined, { timeout: 9000 });
}, 15_000);

/** One line of a text file, in parts, of which the marked ones differ. */
const comparedLine = (number: number, ...text: [string, boolean][]) => ({
  passageId: number,
  place: { kind: "lines" as const, number, label: null, confidence: null, inside: null },
  text: text.map(([part, hit]) => ({ text: part, hit })),
});

test("compare: a rewritten line is one row, the options say what they hide, and no change says so", async () => {
  const core = new SampleCore({ folders: [DOCUMENTS], settings: allSettings({ "scan.onOpen": "off", "search.contents": "off" }) });
  core.write("notes.md", "Goal");
  core.write("Invoice-template.docx", "Goal");
  core.similar = [["notes.md", "Invoice-template.docx", 85]];
  const real = core.compareFiles;
  const asked: boolean[] = [];
  core.compareFiles = async (one, two, options) => {
    asked.push(options.ignoreCase);
    const answer = await real(one, two, options);
    if (options.ignoreCase) return { ...answer, changes: 0, rows: [] };
    return {
      ...answer,
      changes: 1,
      rows: [
        { change: 1, left: comparedLine(11, ["floor: Number,", false]), right: null, skipped: 0 },
        {
          change: 1,
          left: comparedLine(12, ["area: { type: String },", false]),
          right: comparedLine(11, ["area: { type: String, ", false], ["required: true", true], [" },", false]),
          skipped: 0,
        },
      ],
    };
  };
  const user = await open(core);
  await user.click(rail().getByRole("button", { name: "Storage" }));
  await user.click(screen.getByRole("radio", { name: "Similar" }));
  await user.click(button("Read my documents"));
  await user.click(await screen.findByRole("button", { name: "Compare notes.md with Invoice-template.docx" }));

  await screen.findByText("1 change (1 changed line, 1 removed line)");
  screen.getByText("Change 1 of 1");
  expect(button("Previous change")).toHaveProperty("disabled", true);
  expect(button("Next change")).toHaveProperty("disabled", true);
  const changed = [...document.querySelectorAll("td.compare-changed:not(.compare-number)")];
  expect(changed).toHaveLength(2);
  expect(changed[1]?.querySelector("mark")?.textContent).toBe("required: true");
  screen.getByText("Text only; layout and pictures are not compared.");
  expect(screen.queryByText(/is on:/)).toBeNull();
  await expectAccessible();

  await user.click(screen.getByRole("checkbox", { name: "Ignore case" }));
  await screen.findByText("No differences");
  screen.getByText("Ignore case is on: 'Home' and 'home' are treated as equal.");
  screen.getByText("Text only; layout and pictures are not compared. Differences in letter case are ignored.");
  expect([asked[0], asked.at(-1)]).toEqual([false, true]);
});

