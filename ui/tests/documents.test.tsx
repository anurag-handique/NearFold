import type { FileRow } from "../src/bridge/types";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { StrictMode } from "react";
import { expect, test } from "vitest";
import { App } from "../src/app/App";
import { Store } from "../src/app/store";
import { daysTo, inDays } from "../src/features/overview/ComingUp";
import { percents } from "../src/features/overview/Space";
import { SampleCore, allSettings } from "./sample-core";

const quiet = allSettings({ "scan.onOpen": "off" });

async function open(core = new SampleCore({ folders: ["D:\\Documents"], settings: quiet })) {
  const user = userEvent.setup();
  render(
    <StrictMode>
      <App store={new Store(core)} />
    </StrictMode>,
  );
  await waitFor(() => expect(screen.queryByText("Opening the index")).toBeNull());
  return { core, user };
}

const button = (name: string | RegExp) => screen.getByRole("button", { name });

async function expectAccessible() {
  const { violations } = await axe.run(document.body, {
    rules: { "color-contrast": { enabled: false }, region: { enabled: false } },
  });
  expect(violations.map(({ id, nodes }) => `${id}: ${nodes[0]?.html}`)).toEqual([]);
}

test("the tables of a spreadsheet are shown and saved as CSV", async () => {
  const { core, user } = await open();
  await user.keyboard("{Control>}k{/Control}Invoice-tracker.xlsx");
  await user.click(await screen.findByRole("button", { name: "Show tables" }));
  const dialog = within(await screen.findByRole("dialog"));
  await dialog.findByText("North");
  dialog.getByText(/^3 rows, 3 columns\. 1 formula had no saved result and is blank/);
  await expectAccessible();
  await user.selectOptions(dialog.getByRole("combobox", { name: "Table" }), "2");
  dialog.getByText(/Only the start is shown here/);
  await user.click(button("Export CSV"));
  await screen.findByText(/The table was saved\. 1 cell started like a formula/);
  expect(core.savedTables).toEqual([2]);
});

test("a file without tables, or with a fault, says so", async () => {
  const { core, user } = await open();
  core.tables = { problem: null, tables: [], complete: true };
  await user.keyboard("{Control>}k{/Control}Invoice-template.docx");
  await user.click(await screen.findByRole("button", { name: "Show tables" }));
  await screen.findByText("No tables found");
  expect(screen.queryByRole("button", { name: "Export CSV" })).toBeNull();
  await user.click(button("Close"));
  core.tables = { problem: "damaged", tables: [], complete: false };
  await user.click(button("Show tables"));
  await screen.findByText("Damaged, or not a complete document.");
});

test("a doubtful table from a PDF says so before it is saved", async () => {
  const { core, user } = await open();
  const [table] = core.tables.tables;
  if (table) core.tables = { problem: null, complete: false, tables: [{ ...table, place: "Page 3, table 1", doubt: "gaps" }] };
  await user.keyboard("{Control>}k{/Control}Invoice-tracker.xlsx");
  await user.click(await screen.findByRole("button", { name: "Show tables" }));
  await screen.findByText(/no lines between its columns.*Compare it with the PDF/);
  screen.getByText(/Some tables of this file may be missing/);
  await expectAccessible();
});

test("chosen items of a ZIP are extracted only after the plan is approved", async () => {
  const { core, user } = await open();
  await user.keyboard("{Control>}k{/Control}invoices-2024.zip");
  await user.click(await screen.findByRole("button", { name: "See what is inside" }));
  await user.click(await screen.findByRole("checkbox", { name: "Extract notes.txt" }));
  await user.click(button("Extract 1 item…"));
  const dialog = within(await screen.findByRole("dialog"));
  dialog.getByText(/To a new folder: D:\\Out\\invoices-2024/);
  dialog.getByText("Will be left out: 1 item");
  expect([core.planned, core.approved]).toEqual([[["notes.txt"]], []]);
  await expectAccessible();
  await user.click(dialog.getByRole("button", { name: "Extract" }));
  await screen.findByText("3 files written to D:\\Out\\invoices-2024");
  expect(core.approved).toEqual([1]);
  await user.click(button("Show folder"));
  expect(core.revealed).toBe(1);
});

function versionFile(id: number, name: string): FileRow {
  return { id, name, extension: "docx", size: 10, modifiedMs: 0, displayFolder: "D:/Work", cloudOnly: false } as FileRow;
}

function version(file: FileRow, marks: string[], other: number) {
  return { file, marks, with: other, percent: 90, sameText: false, sameTitle: true, byPerson: false };
}

test("versions are shown with reasons, and one can be kept out and taken back", async () => {
  const sample = new SampleCore({ folders: ["D:\\Documents"], settings: quiet });
  sample.documents = new Map([[1, ["Text."]]]);
  const { core, user } = await open(sample);
  const [one, two] = [versionFile(1, "plan v1.docx"), versionFile(2, "plan final.docx")];
  core.versions = {
    items: [{ members: [version(one, ["v1"], two.id), version(two, ["final"], one.id)], more: 0, notes: [{ kind: "severalFinal" }] }],
    nextCursor: null,
  };
  await user.click(button("Storage"));
  await user.click(await screen.findByRole("radio", { name: "Versions" }));
  await screen.findByText("More than one is named as final.");
  screen.getByText(`About 90% of the wording of ${two.name}, same title`);
  await expectAccessible();
  await user.click(button(`${one.name} is not a version`));
  await user.click(await screen.findByRole("button", { name: "Undo" }));
  expect(core.apart).toEqual([
    [one.id, [two.id], true],
    [one.id, [two.id], false],
  ]);
});

/** As a document's date, such as 2027-01-04. */
const dayFromNow = (days: number) => {
  const day = new Date();
  day.setDate(day.getDate() + days);
  return `${day.getFullYear()}-${String(day.getMonth() + 1).padStart(2, "0")}-${String(day.getDate()).padStart(2, "0")}`;
};

const deadline = (id: number, name: string, key: string, days: number | null, meaning: string) => ({
  evidence: { file: versionFile(id, name), line: `The line in ${name}` },
  key,
  day: days === null ? null : dayFromNow(days),
  meaning,
  daysBefore: null,
});

test("the overview shows the dates that come up, soonest first, and leads to them", async () => {
  const sample = new SampleCore({ folders: ["D:\\Documents"], settings: quiet });
  sample.documents = new Map([[1, ["Text."]]]);
  sample.deadlines = {
    due: [],
    // The second says the same again, and the last has no certain day.
    upcoming: [deadline(1, "invoice.pdf", "1", 3, "due"), deadline(1, "invoice.pdf", "2", 3, "due"), deadline(2, "lease.docx", "3", 30, "ends"), deadline(3, "policy.pdf", "4", null, "renews")],
    cut: false,
  };
  const { user } = await open(sample);
  const coming = within(await screen.findByRole("region", { name: "Coming up" }));
  const due = await coming.findByRole("button", { name: /^Due .+, In 3 days, in invoice\.pdf$/ });
  coming.getByRole("button", { name: /^Ends .+, In 30 days, in lease\.docx$/ });
  expect(coming.getAllByRole("button")).toHaveLength(3);
  await expectAccessible();
  await user.click(due);
  expect(await screen.findAllByText("The line in invoice.pdf")).toHaveLength(2);
});

test("the percentages of the types add up to 100, and something is never 0%", () => {
  expect(percents([1, 1, 1])).toEqual(["34%", "33%", "33%"]);
  expect(percents([996, 3, 1, 0])).toEqual(["100%", "<1%", "<1%", "0%"]);
  expect(percents([5])).toEqual(["100%"]);
  expect(percents([0, 0])).toEqual(["0%", "0%"]);
});

test("how far a date is, in words", () => {
  const now = new Date(2026, 11, 31, 23, 30);
  expect(["2026-12-31", "2027-01-01", "2027-01-04", "2026-12-01"].map((day) => daysTo(day, now))).toEqual([0, 1, 4, -30]);
  expect([-30, 0, 1, 7, 90, 1100].map(inDays)).toEqual(["This month", "Today", "Tomorrow", "In 7 days", "In 3 months", "In 3 years"]);
});

test("the overview has no dates when documents are not read", async () => {
  const sample = new SampleCore({ folders: ["D:\\Documents"], settings: { ...quiet, "search.contents": "off" } });
  sample.documents = new Map([[1, ["Text."]]]);
  await open(sample);
  await screen.findByRole("region", { name: "Recent files" });
  expect(screen.queryByRole("region", { name: "Coming up" })).toBeNull();
});

test("dates are shown with their line, can be corrected and reminded of, and a list can be checked", async () => {
  const sample = new SampleCore({ folders: ["D:\\Documents"], settings: quiet });
  sample.documents = new Map([[1, ["Text."]]]);
  const { core, user } = await open(sample);
  const file = versionFile(1, "lease.docx");
  const evidence = { file, line: "Rent due on 5 March 2099" };
  core.entities = { items: [{ key: "n", name: "Northwind Ltd", sure: false, files: 1 }], total: 1, cut: false };
  core.evidence = [evidence];
  core.timeline = { events: [{ evidence, key: "7", day: "2099-03-05", meaning: "due", corrected: false }], open: [{ evidence, key: "8", readings: ["2099-04-03", "2099-03-04"], meaning: null }], cut: false };
  core.deadlines = { due: [], upcoming: [{ evidence, key: "7", day: "2099-03-05", meaning: "due", daysBefore: null }], cut: false };
  core.checks = [{ state: "missing", months: null, ended: null, found: [], mentioned: [] }];

  await user.click(button("Knowledge"));
  await user.click(await screen.findByRole("button", { name: "Northwind Ltd" }));
  await screen.findByText("Rent due on 5 March 2099");
  await expectAccessible();
  await user.click(screen.getByRole("radio", { name: "Timeline" }));
  await user.click(await screen.findByRole("button", { name: "It is 3 April 2099" }));
  await expectAccessible();
  await user.click(screen.getByRole("radio", { name: "Reminders" }));
  await user.selectOptions(await screen.findByRole("combobox"), "7");
  await expectAccessible();
  await user.click(screen.getByRole("radio", { name: "Health checks" }));
  screen.getByText("These are checks to help you, not legal or financial advice.");
  await user.type(screen.getByRole("textbox", { name: "Document 1" }), "passport, visa");
  await user.click(button("Check"));
  await screen.findByText("No file found. It may have another name");
  await expectAccessible();
  expect(core.said).toEqual([
    [1, "8", "2099-04-03", false],
    [1, "7", 7],
    [[{ words: ["passport", "visa"], count: 1, mostMonths: null, mustBeValid: false }]],
  ]);
});
