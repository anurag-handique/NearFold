import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { StrictMode } from "react";
import { afterEach, expect, test, vi } from "vitest";
import { App } from "../src/app/App";
import { Store, isBirthday } from "../src/app/store";
import { firstRun } from "../src/features/onboarding/Onboarding";
import { SampleCore, allSettings } from "./sample-core";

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
const dialog = () => within(screen.getByRole("dialog"));
const button = (name: string | RegExp) => screen.getByRole("button", { name });

async function expectAccessible() {
  const { violations } = await axe.run(document.body, { rules: { "color-contrast": { enabled: false }, region: { enabled: false } } });
  expect(violations.map(({ id, nodes }) => `${id}: ${nodes[0]?.html}`)).toEqual([]);
}

async function setPassword(user: ReturnType<typeof userEvent.setup>, password: string) {
  await user.type(screen.getByLabelText(/^New password/), password);
  await user.type(screen.getByLabelText("The same password again"), `${password}{Enter}`);
}

afterEach(() => {
  firstRun.folders = false;
});

test("a new person is asked for a profile after Welcome, and then comes to the Overview", async () => {
  const core = new SampleCore();
  core.profile = null;
  const user = await open(core);
  await user.click(button("Get started"));
  await user.click(button("Continue"));
  await user.click(button("Continue"));
  await user.click(button("Continue"));
  screen.getByRole("heading", { name: "Set up your profile" });
  await user.type(screen.getByLabelText("Your name"), "Asha{Enter}");
  await user.click(await screen.findByRole("button", { name: "Not now" }));
  await screen.findByRole("heading", { name: "Choose the folders to search" });
  expect(core.profile).toMatchObject({ name: "Asha", finished: true });
});

test("a new person chooses folders, and gives a name, a date and a password while the index is built", async () => {
  firstRun.folders = true;
  const core = new SampleCore();
  core.profile = null;
  core.hello = "ready";
  const user = await open(core);
  await user.click(button("Get started"));
  // The three steps come first, then the folders.
  await user.click(button("Continue"));
  await user.click(button("Continue"));
  await user.click(button("Choose folders"));
  await user.click(button("Add folders"));
  await user.click(button("Start"));
  screen.getByRole("heading", { name: "Set up your profile" });
  expect(core.jobs.length).toBeGreaterThan(0);
  expect(button("Continue")).toHaveProperty("disabled", true);
  expect(document.activeElement).toBe(screen.getByLabelText("Your name"));
  await user.type(screen.getByLabelText("Your name"), "Anurag");
  await user.type(screen.getByLabelText(/^Date of birth/), "2000-02-29");
  await user.click(screen.getByRole("radio", { name: "Rocket" }));
  await expectAccessible();
  await user.click(button("Continue"));
  await screen.findByRole("heading", { name: "Protect it with a password" });
  expect(core.profile).toEqual({ name: "Anurag", birthDate: "2000-02-29", picture: { kind: "icon", name: "rocket" }, finished: false });
  await expectAccessible();

  // Going back keeps what was typed.
  await user.click(button("Back"));
  expect(screen.getByLabelText("Your name")).toHaveProperty("value", "Anurag");
  await user.click(button("Continue"));
  await screen.findByRole("heading", { name: "Protect it with a password" });
  expect(document.activeElement).toBe(screen.getByLabelText(/^New password/));
  await setPassword(user, "eight 88");
  await screen.findByRole("heading", { name: "Write down your recovery key" });
  await user.click(await screen.findByRole("switch", { name: "Open with Windows Hello" }));
  await waitFor(() => expect(core.vault.appHello).toBe(true));
  await expectAccessible();
  await user.click(button("I have written it down"));
  await screen.findByRole("button", { name: "Go to Overview" });
  expect(core.profile).toMatchObject({ finished: true });
  expect(core.vault.appLock).toBe(true);
});

test("somebody with an index from before is asked once, and may go without a password", async () => {
  const core = sample();
  core.profile = null;
  const user = await open(core);
  screen.getByRole("heading", { name: "Set up your profile" });
  expect(screen.queryByRole("button", { name: "Back" })).toBeNull();
  expect(screen.queryByText("Building your index")).toBeNull();
  await user.type(screen.getByLabelText("Your name"), "Asha{Enter}");
  await user.click(await screen.findByRole("button", { name: "Not now" }));
  await screen.findByRole("navigation", { name: "Screens" });
  expect(core.vault.appLock).toBe(false);
  expect(core.profile).toMatchObject({ name: "Asha", birthDate: null, finished: true });
});

test("the profile can be skipped, and the password too", async () => {
  const core = sample();
  core.profile = null;
  const user = await open(core);
  await user.type(screen.getByLabelText("Your name"), "not kept");
  await user.click(button("Not now"));
  await user.click(await screen.findByRole("button", { name: "Not now" }));
  await screen.findByRole("navigation", { name: "Screens" });
  expect(core.profile).toEqual({ name: "", birthDate: null, picture: null, finished: true });
  await user.click(button("Profile"));
  screen.getByText("No name yet");
  await expectAccessible();
});

test("somebody who has a lock already is not asked for another password", async () => {
  const core = sample();
  core.profile = null;
  core.vault = { ...core.vault, appLock: true };
  const user = await open(core);
  await user.type(screen.getByLabelText("Your name"), "Asha{Enter}");
  await screen.findByRole("navigation", { name: "Screens" });
});

test("the profile is changed in Settings", async () => {
  const core = sample();
  const user = await open(core);
  await user.click(button("Profile of Asha"));
  await expectAccessible();
  await user.clear(screen.getByLabelText("Name"));
  await user.type(screen.getByLabelText("Name"), "Asha K");
  await user.tab();
  await screen.findByRole("button", { name: "Profile of Asha K" });
  await user.click(screen.getByRole("radio", { name: "Cat" }));
  await waitFor(() => expect(core.profile?.picture).toEqual({ kind: "icon", name: "cat" }));
  // An empty name is not saved.
  await user.clear(screen.getByLabelText("Name"));
  await user.tab();
  expect(screen.getByLabelText("Name")).toHaveProperty("value", "Asha K");
  expect(core.profile?.name).toBe("Asha K");

  // This browser cannot read pictures, like a damaged file.
  core.photo = new ArrayBuffer(8);
  await user.click(button("Choose a photo…"));
  expect((await screen.findByRole("alert")).textContent).toContain("could not be read");
  expect(core.profile?.picture).toEqual({ kind: "icon", name: "cat" });
});

test("Ask greets by the first name", async () => {
  const core = sample();
  core.giveAi("Gemma 4 E2B");
  core.settings["assistant.on"] = "on";
  const user = await open(core);
  await user.click(button("Profile of Asha"));
  await user.type(screen.getByLabelText("Name"), " Kumar");
  await user.tab();
  await user.click(within(screen.getByRole("navigation", { name: "Screens" })).getByRole("button", { name: "Ask" }));
  await screen.findByRole("heading", { level: 2, name: /^Good (morning|afternoon|evening), Asha$/ });
});

test("the password is changed and turned off only with the old one", async () => {
  const core = sample();
  core.vault = { ...core.vault, appLock: true, sharesPassword: true };
  core.appPassword = "old password";
  const user = await open(core);
  await user.click(button("Profile of Asha"));
  screen.getByText(/It is the password of your vault/);
  await user.click(button("Change password…"));
  await user.type(dialog().getByLabelText("Password"), "wrong");
  await setPassword(user, "eight 88");
  await waitFor(() => expect(dialog().getByRole("alert").textContent).toContain("does not open it"));
  await user.clear(dialog().getByLabelText("Password"));
  await user.type(dialog().getByLabelText("Password"), "old password{Enter}");
  await user.click(await screen.findByRole("button", { name: "I have written it down" }));
  expect(core.appPassword).toBe("eight 88");
  await user.click(button("Turn off…"));
  await expectAccessible();
  await user.type(dialog().getByLabelText("Password"), "eight 88{Enter}");
  await screen.findByRole("button", { name: "Set a password…" });
});

test("Windows Hello opens the lock, and the password still works when it does not", async () => {
  const core = sample();
  core.vault = { ...core.vault, appLock: true, appHello: true };
  core.appLocked = true;
  core.recognised = false;
  core.listRoots = ((list) => async () => {
    // oxlint-disable-next-line no-throw-literal -- commands fail with a plain object
    if (core.appLocked) throw { code: "LOCKED", message: "Neofile is locked." };
    return list();
  })(core.listRoots);
  const user = await open(core);
  await user.click(await screen.findByRole("button", { name: "Use Windows Hello" }));
  await screen.findByText("Windows Hello was cancelled.");
  await expectAccessible();
  core.recognised = true;
  await user.click(button("Use Windows Hello"));
  await screen.findByRole("navigation", { name: "Screens" });
});

test("a birthday is wished on the day", async () => {
  expect(isBirthday("2000-02-29", new Date(2027, 1, 28))).toBe(true);
  expect(isBirthday("2000-02-29", new Date(2028, 1, 28))).toBe(false);
  expect(isBirthday("2000-02-29", new Date(2028, 1, 29))).toBe(true);
  expect(isBirthday("2000-12-31", new Date(2027, 0, 1))).toBe(false);
  vi.useFakeTimers({ toFake: ["Date"], now: new Date(2027, 4, 6, 9) });
  try {
    const core = sample();
    core.profile = { name: "Asha", birthDate: "1999-05-06", picture: null, finished: true };
    await open(core);
    await screen.findByText("Happy birthday, Asha!");
  } finally {
    vi.useRealTimers();
  }
});

test("the status bar locks the app, and only offers it when there is a lock", async () => {
  const core = sample();
  core.vault = { ...core.vault, appLock: true };
  const lockApp = vi.spyOn(core, "lockApp").mockResolvedValue(undefined as never);
  const { unmount } = render(<App store={new Store(core)} />);
  await userEvent.click(await screen.findByRole("button", { name: "Lock Neofile" }));
  expect(lockApp).toHaveBeenCalledOnce();
  unmount();
  core.vault = { ...core.vault, appLock: false };
  render(<App store={new Store(core)} />);
  await screen.findByText(/indexed$/);
  expect(screen.queryByRole("button", { name: "Lock Neofile" })).toBeNull();
});
