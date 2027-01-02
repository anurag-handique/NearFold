import type { AboutCore } from "../src/bridge/core";
import type { Said, Transcribing, VoiceCore, VoiceModel, VoiceStatus } from "../src/bridge/voice";
import { SampleVault } from "./sample-vault";

/** The part of the made-up core that listens. There is no microphone, and nothing is downloaded. */
export class SampleVoice extends SampleVault implements VoiceCore, AboutCore {
  /** The newest version that is published, or an error when set to "offline". */
  newest: string | null = null;
  updateChecks: boolean[] = [];
  releasesOpened = 0;
  getAbout = async () => ({ version: "0.1.0", licences: true });
  readLicences = async () => "Neofile contains the software listed here.";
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
  heard: Said = { text: "Show me the invoices.", words: "invoices", about: null };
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
      voices: [
        { ...model("kokoro-en", "Kokoro", "en", 359_718_988), here: false },
        { ...model("supertonic-hi", "Supertonic 3", "hi", 145_295_768), here: false, licence: "OpenRAIL-M" },
      ],
      adding: [],
      problems: [],
    };
  }
  /** Changes one of them. */
  #change(id: string, change: Partial<VoiceModel>) {
    const changed = (model: VoiceModel) => (model.id === id ? { ...model, ...change } : model);
    if (this.voice) this.voice = { ...this.voice, models: this.voice.models.map(changed), voices: this.voice.voices.map(changed) };
  }
  #check() {
    // oxlint-disable-next-line no-throw-literal -- commands fail with a plain object
    if (this.voiceProblem) throw { code: "UNAVAILABLE", message: this.voiceProblem };
  }
  getVoice = async () => this.voice;
  devices = { microphones: ["Headset", "Webcam"], speakers: ["Headset"] };
  getDevices = async () => this.devices;
  startListening = async () => {
    await this.opening;
    this.#check();
    this.microphone = "open";
  };
  voiceLevel = async () => 0;

  hearSoFar = async () => "";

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
    const model = [...(this.voice?.models ?? []), ...(this.voice?.voices ?? [])].find(({ id }) => id === modelId);
    if (!this.voice || !model) return;
    const now = { id: modelId, name: model.name, file: `${modelId}.onnx`, done: 40_000_000, total: model.size };
    this.voice = { ...this.voice, adding: [...this.voice.adding, now] };
  };
  cancelVoiceDownload = async (id: string) => {
    if (this.voice) {
      this.voice = { ...this.voice, adding: this.voice.adding.filter((each) => each.id !== id) };
      this.#change(id, { partial: 40_000_000 });
    }
  };
  removeVoiceModel = async (modelId: string) => {
    this.#change(modelId, { here: false, partial: 0 });
  };
}
