import type { AboutCore } from "../src/bridge/core";
import type { Said, Transcribing, VoiceCore, VoiceStatus } from "../src/bridge/voice";
import { SampleVault } from "./sample-vault";

/** The part of the made-up core that listens. There is no microphone, and nothing is downloaded. */
export class SampleVoice extends SampleVault implements VoiceCore, AboutCore {
  /** The newest version that is published, or an error when set to "offline". */
  newest: string | null = null;
  updateChecks: boolean[] = [];
  releasesOpened = 0;
  getAbout = async () => ({ version: "0.1.0", licences: true });
  readLicences = async () => "Nearfold contains the software listed here.";
  checkForUpdate = async (pressed: boolean) => {
    this.updateChecks.push(pressed);
    // oxlint-disable-next-line no-throw-literal -- commands fail with a plain object
    if (this.newest === "offline") throw { code: "UNAVAILABLE", message: "GitHub could not be asked for the newest version. Try again later." };
    return { newer: this.newest };
  };
  openReleases = async () => {
    this.releasesOpened += 1;
  };
  voice: VoiceStatus | null = null;
  microphone: "closed" | "open" = "closed";
  heard: Said = { text: "Show me the invoices.", words: "invoices" };
  /** Set to make the next call fail with this text. */
  voiceProblem: string | null = null;
  readTexts: string[] = [];
  /** Lets a test hold back the opening of the microphone. */
  opening: Promise<void> = Promise.resolve();

  addVoice(here: readonly string[] = ["en"]) {
    const model = (id: string, name: string, language: "en" | "hi", size: number) => ({
      id,
      name,
      language,
      maker: "Somebody",
      licence: "MIT",
      size,
      here: here.includes(language),
      partial: 0,
    });
    this.voice = {
      models: [model("whisper-base-en", "Whisper base", "en", 160_626_066), model("indicconformer-hi", "IndicConformer Hindi", "hi", 197_663_198)],
      adding: [],
      problems: [],
    };
  }
  #check() {
    // oxlint-disable-next-line no-throw-literal -- commands fail with a plain object
    if (this.voiceProblem) throw { code: "UNAVAILABLE", message: this.voiceProblem };
  }
  getVoice = async () => this.voice;
  startListening = async () => {
    await this.opening;
    this.#check();
    this.microphone = "open";
  };
  finishListening = async () => {
    this.microphone = "closed";
    this.#check();
    return this.heard;
  };
  stopVoice = async () => {
    this.microphone = "closed";
  };
  readAloud = async (text: string) => {
    this.readTexts.push(text);
  };
  transcribing: Transcribing = { now: null, waiting: [], ended: [] };
  transcribeFile = async (fileId: number, language: "en" | "hi") => {
    this.#check();
    this.transcribing = { ...this.transcribing, now: { fileId, name: `file ${fileId}, ${language}`, doneMs: 65_000, totalMs: 3_700_000 } };
  };
  getTranscribing = async () => (this.voice ? this.transcribing : null);
  cancelTranscript = async () => {
    this.transcribing = { ...this.transcribing, now: null };
  };
  downloadVoiceModel = async (modelId: string) => {
    const model = this.voice?.models.find(({ id }) => id === modelId);
    if (!this.voice || !model) return;
    const now = { id: modelId, name: model.name, file: `${modelId}.onnx`, done: 40_000_000, total: model.size };
    this.voice = { ...this.voice, adding: [...this.voice.adding, now] };
  };
  cancelVoiceDownload = async (id: string) => {
    if (this.voice) {
      const models = this.voice.models.map((model) => (model.id === id ? { ...model, partial: 40_000_000 } : model));
      this.voice = { ...this.voice, adding: this.voice.adding.filter((each) => each.id !== id), models };
    }
  };
  removeVoiceModel = async (modelId: string) => {
    if (!this.voice) return;
    const models = this.voice.models.map((model) => (model.id === modelId ? { ...model, here: false, partial: 0 } : model));
    this.voice = { ...this.voice, models };
  };
}
