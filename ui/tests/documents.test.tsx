import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { StrictMode } from "react";
import { expect, test } from "vitest";
import { App } from "../src/app/App";
import { Store } from "../src/app/store";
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
