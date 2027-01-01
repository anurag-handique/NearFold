import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { StrictMode } from "react";
import { expect, test } from "vitest";
import { App } from "../src/app/App";
import { Store } from "../src/app/store";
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

function sample(settings: Record<string, string> = {}) {
  const core = new SampleCore({
    folders: ["D:\\Documents"],
    files: 40,
    settings: allSettings({ "scan.onOpen": "off", "voice.on": "on", ...settings }),
  });
  core.addVoice();
  return core;
}

const button = (name: string | RegExp) => screen.getByRole("button", { name });
const panel = () => screen.queryByRole("region", { name: "Voice" });
const hold = () => fireEvent.keyDown(window, { code: "Space", key: " ", ctrlKey: true });
const letGo = () => fireEvent.keyUp(window, { code: "Space", key: " ", ctrlKey: true });

async function expectAccessible() {
  const { violations } = await axe.run(document.body, { rules: { "color-contrast": { enabled: false }, region: { enabled: false } } });
  expect(violations.map(({ id, nodes }) => `${id}: ${nodes[0]?.html}`)).toEqual([]);
}

test("holding the key listens, and what was said is searched for", async () => {
  const core = sample({ "voice.read": "on" });
  await open(core);
  hold();
  await waitFor(() => expect(core.microphone).toBe("open"));
  await screen.findByText("Listening");
  screen.getByText("Release the key to stop.");
  await expectAccessible();
  letGo();
  await screen.findByText(/You said: “Show me the invoices.”/);
  expect(core.microphone).toBe("closed");
  expect(screen.getByLabelText<HTMLInputElement>("Search files by name or folder").value).toBe("invoices");
  await waitFor(() => expect(core.readTexts).toHaveLength(1));
  await expectAccessible();
  fireEvent.keyDown(window, { key: "Escape" });
  await waitFor(() => expect(panel()).toBeNull());
  // Esc closed the panel, and left the search alone.
  expect(screen.getByLabelText<HTMLInputElement>("Search files by name or folder").value).toBe("invoices");
});

test("a key let go early, Esc and another window all close the microphone", async () => {
  const core = sample();
  await open(core);
  const gate: { open?: () => void } = {};
  core.opening = new Promise((resolve) => {
    gate.open = resolve;
  });
  hold();
  await screen.findByText("Opening the microphone…");
  letGo();
  await act(async () => gate.open?.());
  await screen.findByText(/You said/);
  expect(core.microphone).toBe("closed");

  for (const stop of [() => fireEvent.keyDown(window, { key: "Escape" }), () => fireEvent.blur(window)]) {
    hold();
    await waitFor(() => expect(core.microphone).toBe("open"));
    await screen.findByText("Listening");
    stop();
    await waitFor(() => expect(core.microphone).toBe("closed"));
    expect(panel()).toBeNull();
    letGo();
    expect(panel()).toBeNull();
  }
});

test("the button works without holding anything, and problems are told", async () => {
  const core = sample();
  const user = await open(core);
  await user.click(button("Talk"));
  await screen.findByText("Press Stop when you are done.");
  await user.click(button("Stop"));
  await screen.findByText(/You said/);
  core.voiceProblem = "No microphone was found. Connect one and try again.";
  await user.click(button("Talk"));
  await screen.findByText(/No microphone was found/);
  await expectAccessible();
  await user.click(within(panel()!).getByRole("button", { name: "Close" }));
  expect(panel()).toBeNull();
});

test("nothing listens while voice is off, has no model, or a dialog is open", async () => {
  const core = sample({ "voice.on": "off" });
  const user = await open(core);
  hold();
  letGo();
  expect(screen.queryByRole("button", { name: "Talk" })).toBeNull();
  await user.click(button("Settings"));
  await user.click(button("Voice"));
  await user.click(screen.getByRole("switch", { name: "Use voice" }));
  await user.click(await screen.findByRole("radio", { name: "Hindi" }));
  await screen.findByText("A model for this language is missing");
  expect(screen.queryByRole("button", { name: "Talk" })).toBeNull();
  await expectAccessible();
  await user.click(button("Download IndicConformer Hindi"));
  await screen.findByRole("dialog");
  hold();
  expect(core.microphone).toBe("closed");
  await expectAccessible();
  await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Download" }));
  await user.click(await screen.findByRole("button", { name: "Pause IndicConformer Hindi" }));
  await user.click(await screen.findByRole("button", { name: "Remove IndicConformer Hindi" }));
  await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Remove model" }));
  await screen.findByRole("button", { name: "Download IndicConformer Hindi" });
});

test("a version without voice says nothing about it", async () => {
  const core = sample();
  core.voice = null;
  const user = await open(core);
  await user.click(button("Settings"));
  expect(screen.queryByRole("button", { name: "Voice" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Talk" })).toBeNull();
});

test("with a model for answers, a spoken question is answered and read aloud", async () => {
  const core = sample({ "voice.read": "on", "assistant.on": "on" });
  core.giveAi("Gemma 4 E2B");
  core.heard = { text: "How much is the rent?", words: "rent", about: null };
  core.outcome = () => ({ kind: "ask", question: "How much is the rent?" });
  core.reply = { state: "answered", statements: [{ text: "The rent is 18,500 a month.", sources: [] }] };
  const user = await open(core);
  await user.click(button("Talk"));
  await user.click(await screen.findByRole("button", { name: "Stop" }));
  await waitFor(() => expect(core.question?.question).toBe("How much is the rent?"), { timeout: 4000 });
  expect(core.tasks.at(-1)).toEqual({ kind: "request", text: "How much is the rent?" });
  await waitFor(() => expect(core.readTexts).toEqual(["The rent is 18,500 a month."]), { timeout: 4000 });

  // The same words again are a new request, also from the same screen.
  const before = core.tasks.length;
  await user.click(button("Talk"));
  await user.click(await screen.findByRole("button", { name: "Stop" }));
  await waitFor(() => expect(core.tasks.length).toBeGreaterThan(before));
}, 15_000);

test("a spoken question about Nearfold is answered in place, with and without a model", async () => {
  const core = sample({ "voice.read": "on" });
  core.heard = { text: "What can you do?", words: "What can you do?", about: "I can:\n• find files\n• answer questions" };
  const user = await open(core);
  await user.click(button("Talk"));
  await user.click(await screen.findByRole("button", { name: "Stop" }));
  await screen.findByText(/• find files/);
  expect(core.readTexts).toEqual(["I can:\nfind files\nanswer questions"]);
  expect(screen.queryByLabelText<HTMLInputElement>("Search files by name or folder")?.value ?? "").toBe("");
  expect(core.tasks).toEqual([]);
  await expectAccessible();
});

test("a spoken change only leads to a plan", async () => {
  const core = sample({ "assistant.on": "on", "assistant.suggestChanges": "ask" });
  core.organise = true;
  core.giveAi("Gemma 4 E2B");
  core.heard = { text: "Rename the lease.", words: "lease", about: null };
  core.outcome = () => ({
    kind: "changes",
    plan: core.makePlan("D:\\Documents", [
      { number: 0, name: "lease.pdf", folder: "", newFolder: "", newName: "Lease.pdf", renamed: false, problem: null },
    ]),
  });
  const user = await open(core);
  await user.click(button("Talk"));
  await user.click(await screen.findByRole("button", { name: "Stop" }));
  await screen.findByRole("heading", { name: "What would change" }, { timeout: 4000 });
  expect(core.changes).toEqual([]);
}, 15_000);

test("a recording is transcribed, and what was said is found with its time", async () => {
  const core = sample();
  const [file] = core.files;
  if (!file) throw new Error("no file");
  Object.assign(file, { name: "Interview.m4a", extension: "m4a", recording: true });
  core.documents = new Map();
  const user = await open(core);
  await user.keyboard("{Control>}k{/Control}Interview");
  await user.click(await screen.findByText("Interview.m4a"));
  await user.click(await screen.findByRole("button", { name: "Transcribe…" }));
  await screen.findByRole("radio", { name: "English" });
  // Only the model that is here is offered.
  expect(screen.queryByRole("radio", { name: "Hindi" })).toBeNull();
  await expectAccessible();
  await user.click(button("Transcribe"));
  await screen.findByText("Transcribing, 1:05 of 1:01:40");
  await expectAccessible();

  core.write("Interview.m4a", "Thanks for joining.", "The deadline is the end of March.");
  core.transcribing = { now: null, waiting: [], ended: [{ number: 1, fileId: file.id, name: file.name, problem: null, partial: true }] };
  await screen.findByText(/“Interview.m4a” was transcribed. Some of its sound could not be read./, undefined, { timeout: 3000 });
  await screen.findByRole("heading", { name: "At 3:15" });
  screen.getByText(/It can contain mistakes/);
  screen.getByText("The deadline is the end of March.");
});

test("without a speech model, a transcript leads to Settings", async () => {
  const core = sample();
  core.addVoice([]);
  const [file] = core.files;
  if (!file) throw new Error("no file");
  Object.assign(file, { name: "Interview.m4a", extension: "m4a", recording: true });
  core.documents = new Map();
  const user = await open(core);
  await user.keyboard("{Control>}k{/Control}Interview");
  await user.click(await screen.findByText("Interview.m4a"));
  await user.click(await screen.findByRole("button", { name: "Transcribe…" }));
  await user.click(button("Choose a speech model"));
  await screen.findByRole("heading", { name: "Speech models" });
});

test("a voice for reading aloud is added after its rules were shown, and never counts as a speech model", async () => {
  const core = sample();
  core.addVoice([]);
  const user = await open(core);
  await user.keyboard("{Control>},{/Control}");
  await user.click(await screen.findByRole("button", { name: "Voice" }));
  await screen.findByRole("heading", { name: "Voices for reading aloud" });
  await user.click(button("Download Supertonic 3"));
  const dialog = await screen.findByRole("dialog");
  within(dialog).getByText("Rules of this licence");
  await expectAccessible();
  await user.click(within(dialog).getByRole("button", { name: "Download" }));
  await user.click(await screen.findByRole("button", { name: "Pause Supertonic 3" }));
  await screen.findByRole("button", { name: "Resume Supertonic 3" });
  core.voice?.voices.forEach((voice) => Object.assign(voice, { here: true }));
  // Without a model that listens there is still nothing to talk to.
  screen.getByText("A model for this language is missing");
  expect(screen.queryByRole("button", { name: "Talk" })).toBeNull();
  await user.click(button("Download Kokoro"));
  expect(within(await screen.findByRole("dialog")).queryByText("Rules of this licence")).toBeNull();
});
