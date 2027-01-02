import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { StrictMode } from "react";
import { expect, test } from "vitest";
import { App } from "../src/app/App";
import { Store } from "../src/app/store";
import { SampleCore, allSettings } from "./sample-core";
import { RECOVERY_KEY, VAULT_PASSWORD } from "./sample-vault";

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

const sample = () => new SampleCore({ folders: ["D:\\Documents"], settings: allSettings({ "scan.onOpen": "off" }) });
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const vault = () => within(screen.getByRole("region", { name: "Vault" }));
const dialog = () => within(screen.getByRole("dialog"));

async function expectAccessible() {
  const { violations } = await axe.run(document.body, { rules: { "color-contrast": { enabled: false }, region: { enabled: false } } });
  expect(violations.map(({ id, nodes }) => `${id}: ${nodes[0]?.html}`)).toEqual([]);
}

function makeOpen(core: SampleCore) {
  core.vault = { ...core.vault, state: "open", folder: "D:\\Safe\\Neofile vault", confirmed: true };
}

test("a vault is made, and takes files only after the recovery key was typed back", async () => {
  const core = sample();
  const user = await open(core);
  await user.click(button("Privacy"));
  await user.click(button("Make a vault…"));
  const next = dialog().getByRole("button", { name: "Choose where to make it" });
  await user.type(screen.getByLabelText(/^New password/), "too short");
  await user.type(screen.getByLabelText("The same password again"), "too short");
  expect(next).toHaveProperty("disabled", true);
  await user.clear(screen.getByLabelText(/^New password/));
  await user.type(screen.getByLabelText(/^New password/), VAULT_PASSWORD);
  expect(next).toHaveProperty("disabled", true);
  await user.clear(screen.getByLabelText("The same password again"));
  await user.type(screen.getByLabelText("The same password again"), VAULT_PASSWORD);
  await expectAccessible();
  await user.click(next);

  const key = await screen.findByRole("list", { name: "Recovery key" });
  expect(key.textContent).toContain(RECOVERY_KEY.split("-")[0]);
  await expectAccessible();
  await user.click(button("I have written it down"));
  await user.type(screen.getByLabelText("Part 2 of the recovery key"), "wrong");
  await user.type(screen.getByLabelText("Part 7 of the recovery key"), "Y6BS");
  await user.click(button("Finish"));
  expect(screen.getByRole("alert").textContent).toContain("not what the key says");
  expect(core.vault.confirmed).toBe(false);
  await user.clear(screen.getByLabelText("Part 2 of the recovery key"));
  await user.type(screen.getByLabelText("Part 2 of the recovery key"), "m9xa");
  await user.click(button("Finish"));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(core.vault.confirmed).toBe(true);
  vault().getByText("No files yet");
  await expectAccessible();
});

test("a file goes in, and its original is deleted only by a second yes", async () => {
  const core = sample();
  makeOpen(core);
  core.synced = true;
  const user = await open(core);
  await user.click(button("Files"));
  const [, first] = within(await screen.findByRole("grid")).getAllByRole("row");
  await user.click(first as HTMLElement);
  await user.click(await screen.findByRole("button", { name: "Put in the vault…" }));
  core.addFails = "Another program is using the file. Close it there first.";
  await user.click(button("Put in the vault"));
  await waitFor(() => expect(dialog().getByRole("alert").textContent).toContain("Another program"));
  core.addFails = null;
  await user.click(button("Put in the vault"));
  await screen.findByRole("heading", { name: "The copy is in the vault. Delete the original?" });
  dialog().getByText(/That service may keep the file/);
  expect(core.removedOriginals).toEqual([]);
  await expectAccessible();
  await user.click(button("Delete the original"));
  await waitFor(() => expect(core.removedOriginals).toHaveLength(1));

  await user.click(button("Privacy"));
  await user.click(vault().getByRole("button", { name: /^Show the text of/ }));
  await dialog().findByText("Rent 18,500 a month.");
  await user.click(button("Done"));
  await user.click(vault().getByRole("button", { name: /^Save a copy of/ }));
  await screen.findByText(/Saved, not encrypted: E:/);
  await user.click(vault().getByRole("button", { name: /^Delete .* from the vault$/ }));
  await user.click(dialog().getByRole("button", { name: "Delete from the vault" }));
  await vault().findByText("No files yet");
});

test("a locked vault shows no names, and opens with either secret", async () => {
  const core = sample();
  makeOpen(core);
  await core.addToVault([7]);
  const user = await open(core);
  await user.click(button("Privacy"));
  vault().getByText("File 7");
  await user.click(vault().getByRole("button", { name: "Lock" }));
  await vault().findByText("The vault is locked");
  expect(vault().queryByText("File 7")).toBeNull();
  await user.click(vault().getByRole("button", { name: "Unlock…" }));
  await user.type(screen.getByLabelText("Password"), "not the password{Enter}");
  await waitFor(() => expect(dialog().getByRole("alert").textContent).toContain("does not open it"));
  await expectAccessible();
  await user.click(button("Use the recovery key"));
  await user.type(screen.getByLabelText("Recovery key"), `${RECOVERY_KEY}{Enter}`);
  await vault().findByText("File 7");
});

test("a locked window shows nothing but the lock", async () => {
  const core = sample();
  makeOpen(core);
  const user = await open(core);
  await user.click(button("Privacy"));
  await user.click(vault().getByRole("button", { name: "Set up" }));
  await user.click(button("Set a password…"));
  await user.type(screen.getByLabelText(/^New password, 8/), "eight 88");
  await user.type(screen.getByLabelText("The same password again"), "eight 88{Enter}");
  await screen.findByRole("list", { name: "Recovery key" });
  await expectAccessible();
  await user.click(button("I have written it down"));
  await expectAccessible();
  await user.click(button("Lock now"));
  await screen.findByRole("heading", { name: "Neofile is locked" });
  await screen.findByText("Asha");
  expect(screen.queryByRole("button", { name: "Use Windows Hello" })).toBeNull();
  expect(screen.queryByRole("navigation")).toBeNull();
  await expectAccessible();
  await user.type(screen.getByLabelText("Password"), `${VAULT_PASSWORD}{Enter}`);
  await waitFor(() => expect(screen.getByRole("alert").textContent).toContain("does not open it"));
  await user.clear(screen.getByLabelText("Password"));
  await user.type(screen.getByLabelText("Password"), "eight 88{Enter}");
  await screen.findByRole("navigation", { name: "Screens" });
});

test("a spinner takes the place of the password until the app is open", async () => {
  const core = sample();
  core.vault = { ...core.vault, appLock: true };
  core.appLocked = true;
  const roots = core.listRoots.bind(core);
  const waiting: (() => void)[] = [];
  const slow = new Promise<void>((resolve) => {
    waiting.push(resolve);
  });
  core.listRoots = async () => {
    // oxlint-disable-next-line no-throw-literal -- commands fail with a plain object
    if (core.appLocked) throw { code: "LOCKED", message: "Neofile is locked." };
    await slow;
    return roots();
  };
  const user = await open(core);
  const field = await screen.findByLabelText("Password");
  core.unlockApp = () => {
    core.appLocked = false;
    return Promise.resolve();
  };
  await user.type(field, "eight 88{Enter}");
  await screen.findByText("Opening Neofile…");
  await new Promise((resolve) => setTimeout(resolve, 50));
  screen.getByText("Opening Neofile…");
  expect(screen.queryByText("Opening the index")).toBeNull();
  await expectAccessible();
  for (const go of waiting) go();
  await screen.findByRole("navigation", { name: "Screens" });
});

test("it is noticed when Neofile locked itself", async () => {
  const core = sample();
  makeOpen(core);
  core.vault.appLock = true;
  const store = new Store(core);
  render(<App store={store} />);
  await screen.findByRole("navigation", { name: "Screens" });
  await core.lockApp();
  await store.checkLock();
  await screen.findByRole("heading", { name: "Neofile is locked" });
});

test("a vault whose drive is away can be forgotten or found again", async () => {
  const core = sample();
  core.vault = { ...core.vault, state: "missing", folder: "E:\\Neofile vault" };
  const user = await open(core);
  await user.click(button("Privacy"));
  await user.click(vault().getByRole("button", { name: "Choose its folder…" }));
  await vault().findByText("The vault is locked");
  await user.click(vault().getByRole("button", { name: "Forget it…" }));
  await user.click(dialog().getByRole("button", { name: "Forget it" }));
  await vault().findByRole("button", { name: "Make a vault…" });
});
