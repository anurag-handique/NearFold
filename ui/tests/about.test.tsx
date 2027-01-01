import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { expect, test } from "vitest";
import { App } from "../src/app/App";
import { Store } from "../src/app/store";
import { SampleCore, allSettings } from "./sample-core";

const sample = (settings: Record<string, string> = {}) =>
  new SampleCore({ folders: ["D:\\Documents"], files: 5, settings: allSettings({ "scan.onOpen": "off", ...settings }) });

async function open(core: SampleCore) {
  const user = userEvent.setup();
  render(<App store={new Store(core)} />);
  await waitFor(() => expect(screen.queryByText("Opening the index")).toBeNull());
  return user;
}

async function about(core: SampleCore) {
  const user = await open(core);
  await user.click(screen.getByRole("button", { name: "Settings" }));
  await user.click(screen.getByRole("button", { name: "About" }));
  await screen.findByText("Version 0.1.0");
  return user;
}

test("GitHub is asked only when the person presses the button, unless it is switched on", async () => {
  const core = sample();
  const user = await about(core);
  expect(core.updateChecks).toEqual([]);
  expect(screen.getByRole<HTMLInputElement>("switch", { name: "Look for a newer version at each start" }).checked).toBe(false);
  await user.click(screen.getByRole("button", { name: "Check now" }));
  await screen.findByText("None");
  core.newest = "0.2.0";
  await user.click(screen.getByRole("button", { name: "Check now" }));
  await screen.findByText(/Version 0.2.0 is there. Installing it over this one keeps your index/);
  await user.click(screen.getByRole("button", { name: "Open the download page" }));
  expect(core.releasesOpened).toBe(1);
  expect(core.updateChecks).toEqual([true, true]);
  const { violations } = await axe.run(document.body, { rules: { "color-contrast": { enabled: false }, region: { enabled: false } } });
  expect(violations.map(({ id }) => id)).toEqual([]);
});

test("when it is switched on, a newer version is told at the start, and being offline is not", async () => {
  const core = sample({ "privacy.updateCheck": "on" });
  core.newest = "0.2.0";
  await open(core);
  await screen.findByText(/Nearfold 0.2.0 is there/);
  expect(core.updateChecks).toEqual([false]);

  const offline = sample({ "privacy.updateCheck": "on" });
  offline.newest = "offline";
  document.body.replaceChildren();
  await open(offline);
  await waitFor(() => expect(offline.updateChecks).toEqual([false]));
  await act(async () => {});
  expect(screen.queryByText(/could not be asked/)).toBeNull();
});

test("a check that fails says so, and the licences can be read", async () => {
  const core = sample();
  core.newest = "offline";
  const user = await about(core);
  await user.click(screen.getByRole("button", { name: "Check now" }));
  await screen.findByText(/GitHub could not be asked/);
  await user.click(screen.getByRole("button", { name: "Show licences" }));
  await screen.findByDisplayValue(/contains the software listed here/);
});
