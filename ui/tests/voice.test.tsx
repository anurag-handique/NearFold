import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { StrictMode } from "react";
import { expect, test, vi } from "vitest";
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
  await screen.findByText("Press Done when you have finished.");
  await user.click(button("Done"));
  await screen.findByText(/You said/);
  core.voiceProblem = "No microphone was found. Connect one and try again.";
  await user.click(button("Talk"));
  await screen.findByText(/No microphone was found/);
  await expectAccessible();
  await user.click(within(panel()!).getByRole("button", { name: "Close" }));
  expect(panel()).toBeNull();
});

test("the microphone in the question box listens, and words that may still change are paler", async () => {
  const core = sample({ "assistant.on": "on" });
  core.giveAi("Gemma 4 E2B");
  const user = await open(core);
  await user.click(within(screen.getByRole("navigation")).getByRole("button", { name: "Ask" }));
  const heard = ["Find the bell", "Find the bill from", "Find the bill from October"];
  const gate: { open?: () => void } = {};
  const looked = new Promise<void>((resolve) => {
    gate.open = resolve;
  });
  // Somebody still speaks, so that no pause ends it while the page is checked.
  core.voiceLevel = async () => 60;
  core.hearSoFar = async () => {
    // The last words wait until the paler ones were looked at.
    if (heard.length === 1) await looked;
    return heard.shift() ?? "Find the bill from October";
  };
  await user.type(await screen.findByLabelText("Your question"), "rent");
  await user.click(button("Speak"));
  await waitFor(() => expect(core.microphone).toBe("open"));
  expect((await within(panel()!).findByText("bill from", undefined, { timeout: 3000 })).className).toBe("muted");
  gate.open?.();
  const words = () => panel()!.querySelector(".talk-box-words")!;
  await waitFor(() => expect(words().textContent).toBe("Find the bill from October"), { timeout: 3000 });
  await waitFor(() => expect(words().querySelector(".muted")).toBeNull(), { timeout: 3000 });
  await expectAccessible();
  // The words are in the box alone, and what was written before is there again after Cancel.
  expect(screen.getAllByText("Listening")).toHaveLength(1);
  await user.click(button("Cancel"));
  await waitFor(() => expect(core.microphone).toBe("closed"));
  expect(screen.getByLabelText<HTMLTextAreaElement>("Your question").value).toBe("rent");
  await user.click(button("Speak"));
  await waitFor(() => expect(core.microphone).toBe("open"));
  await user.click(button("Send"));
  await waitFor(() => expect(core.microphone).toBe("closed"));
});

test("before voice is set up, the microphone in the question box leads to its settings", async () => {
  const core = sample({ "voice.on": "off", "assistant.on": "on" });
  core.giveAi("Gemma 4 E2B");
  const user = await open(core);
  await user.click(within(screen.getByRole("navigation")).getByRole("button", { name: "Ask" }));
  await user.click(await screen.findByRole("button", { name: "Set up voice" }));
  await screen.findByRole("switch", { name: "Use voice" });
  expect(core.microphone).toBe("closed");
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
  await user.click(await screen.findByRole("button", { name: "Done" }));
  await waitFor(() => expect(core.question?.question).toBe("How much is the rent?"), { timeout: 4000 });
  expect(core.tasks.at(-1)).toEqual({ kind: "request", text: "How much is the rent?" });
  await waitFor(() => expect(core.readTexts).toEqual(["The rent is 18,500 a month."]), { timeout: 4000 });

  // The same words again are a new request, also from the same screen.
  const before = core.tasks.length;
  await user.click(button("Talk"));
  await user.click(await screen.findByRole("button", { name: "Send" }));
  await waitFor(() => expect(core.tasks.length).toBeGreaterThan(before));
}, 15_000);

test("a spoken question about Neofile is answered in place, with and without a model", async () => {
  const core = sample({ "voice.read": "on" });
  core.heard = { text: "What can you do?", words: "What can you do?", about: "I can:\n1. Find files: by name\n2. Answer questions: from your documents" };
  const user = await open(core);
  await user.click(button("Talk"));
  await user.click(await screen.findByRole("button", { name: "Done" }));
  expect((await screen.findAllByText(/^(Find files|Answer questions):$/)).map((title) => title.closest("li")?.textContent)).toEqual(["Find files: by name", "Answer questions: from your documents"]);
  expect(core.readTexts).toEqual(["I can:\nFind files: by name.\nAnswer questions: from your documents."]);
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
    newFolder: null,
    needed: false,
  });
  const user = await open(core);
  await user.click(button("Talk"));
  await user.click(await screen.findByRole("button", { name: "Done" }));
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

test("a message and its answer can be copied, shared, read aloud, changed and asked again", async () => {
  const core = new SampleCore({ folders: ["D:\\Documents"], files: 5 });
  Object.assign(core.settings, allSettings, { "assistant.on": "on", "voice.on": "on", "voice.read": "on" });
  core.giveAi("Gemma 4 E2B");
  const file = core.files[0]!;
  const place = { kind: "page", number: 2, label: null, confidence: null, inside: null } as const;
  core.reply = { state: "answered", statements: [{ text: "The rent is 900.", sources: [1] }], sources: [{ number: 1, passageId: 1, file, place, quote: "Rent: 900" }] };
  const user = await open(core);
  await user.click(within(screen.getByRole("navigation", { name: "Screens" })).getByRole("button", { name: "Ask" }));
  await user.type(await screen.findByLabelText("Your question"), "What is the rent?{Enter}");
  const answer = within(await screen.findByLabelText("This answer", undefined, { timeout: 4000 }));
  const mine = within(screen.getByLabelText("Your message"));
  await user.click(mine.getByRole("button", { name: "Copy" }));
  expect(await navigator.clipboard.readText()).toBe("What is the rent?");
  expect(mine.getByRole("button", { name: "Copied" })).toBeTruthy();
  await user.click(answer.getByRole("button", { name: "Copy" }));
  const text = await navigator.clipboard.readText();
  expect(text).toBe(`The rent is 900. [1]\n\nSources:\n[1] ${file.name}, Page 2`);
  // The folder can name the person.
  expect(text).not.toContain(file.displayFolder);
  await user.click(answer.getByRole("button", { name: "Share" }));
  expect(core.shared).toEqual([text]);
  await user.click(answer.getByRole("button", { name: "Read aloud" }));
  expect(core.readTexts).toEqual(["The rent is 900."]);
  await expectAccessible();
  await user.click(mine.getByRole("button", { name: "Edit" }));
  expect(screen.getByLabelText<HTMLInputElement>("Your question").value).toBe("What is the rent?");
  await user.click(answer.getByRole("button", { name: "Ask again" }));
  await waitFor(() => expect(screen.getAllByText("What is the rent?", { selector: "h2" })).toHaveLength(2));
}, 15_000);

test("without a share panel there is no button for it", async () => {
  const core = sample({});
  core.canShare = async () => false;
  core.giveAi("Gemma 4 E2B");
  core.reply = { state: "answered", statements: [{ text: "Yes.", sources: [] }] };
  Object.assign(core.settings, { "assistant.on": "on" });
  const user = await open(core);
  await user.click(within(screen.getByRole("navigation", { name: "Screens" })).getByRole("button", { name: "Ask" }));
  await user.type(await screen.findByLabelText("Your question"), "Well?{Enter}");
  await screen.findByLabelText("This answer", undefined, { timeout: 4000 });
  expect(screen.queryByRole("button", { name: "Share" })).toBeNull();
});

test("the chat moves to the newest question, and stays where the person scrolls", async () => {
  const core = sample({ "assistant.on": "on" });
  core.giveAi("Gemma 4 E2B");
  core.reply = { state: "answered", statements: [{ text: "Yes.", sources: [] }] };
  // There is no layout in a test: a talk of 1000 in a view of 400, in which the last turn begins at 500.
  const sizes = [vi.spyOn(HTMLElement.prototype, "scrollHeight", "get").mockReturnValue(1000), vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(400)];
  const place = vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function at(this: Element) {
    const view = this.closest(".chat");
    return new DOMRect(0, this.matches(".ask-result") && view ? 500 - view.scrollTop : 0, 0, 0);
  });
  try {
    const user = await open(core);
    await user.click(within(screen.getByRole("navigation", { name: "Screens" })).getByRole("button", { name: "Ask" }));
    await user.type(await screen.findByLabelText("Your question"), "First?{Enter}");
    await screen.findByLabelText("This answer", undefined, { timeout: 4000 });
    const view = document.querySelector(".chat")!;
    expect(view.scrollTop).toBe(500);
    view.scrollTop = 0;
    await user.type(screen.getByLabelText("Your question"), "Second?");
    expect(view.scrollTop).toBe(0);
    await user.keyboard("{Enter}");
    await waitFor(() => expect(view.scrollTop).toBe(500));
  } finally {
    for (const spy of [...sizes, place]) spy.mockRestore();
  }
}, 15_000);

test("the microphone and the keys to talk are chosen in Settings", async () => {
  const core = sample({ "voice.microphone": "Old microphone" });
  const user = await open(core);
  await user.keyboard("{Control>},{/Control}");
  await user.click(button("Voice"));
  const microphone = await screen.findByRole("combobox", { name: "Microphone" });
  await screen.findByText("Not connected now, so the one of the system is used");
  await user.selectOptions(microphone, "Headset");
  expect(core.settings["voice.microphone"]).toBe("Headset");
  await user.selectOptions(screen.getByRole("combobox", { name: "Hold to talk" }), "F8");
  await expectAccessible();
  hold();
  expect(panel()).toBeNull();
  fireEvent.keyDown(window, { code: "F8", key: "F8" });
  await waitFor(() => expect(panel()).not.toBeNull());
  fireEvent.keyUp(window, { code: "F8", key: "F8" });
  await waitFor(() => expect(screen.queryByText("Listening")).toBeNull());
});
