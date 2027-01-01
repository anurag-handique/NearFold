import type { ModelProblem } from "./types";

export type VoiceModel = {
  id: string;
  name: string;
  language: "en" | "hi";
  maker: string;
  licence: string;
  size: number;
  /** Its files are in Nearfold's folder. */
  here: boolean;
  /** Bytes of a download that stopped before the end. */
  partial: number;
};
export type VoiceStatus = {
  /** What turns speech into text. */
  models: VoiceModel[];
  /** What reads aloud. Without one, a voice of the system does. */
  voices: VoiceModel[];
  /** What is being downloaded now, the oldest first. `file` is the one of its files that is fetched now. */
  adding: { id: string; name: string; file: string; done: number; total: number }[];
  /** Why downloads did not work. At most one for each model, until it is tried again. */
  problems: ModelProblem[];
};
/** `words` are those of the text to search for, without such as "show me the". */
export type Said = { text: string; words: string; /** The answer, if it was a question about Nearfold itself. */ about: string | null };

/** Recordings and videos whose speech is written down, one after the other. */
export type Transcribing = {
  now: { fileId: number; name: string; doneMs: number; totalMs: number | null } | null;
  waiting: { fileId: number; name: string }[];
  /** The last ones that ended, the newest at the end. `number` counts from 1 since the app was opened. */
  ended: { number: number; fileId: number; name: string; problem: string | null; partial: boolean }[];
};

/** Requests by voice. The sound never reaches the window. Part of `Core`. */
export type VoiceCore = {
  /** Null when this version comes without voice. */
  getVoice(): Promise<VoiceStatus | null>;
  /** Opens the microphone. It closes by itself after a minute. */
  startListening(): Promise<void>;
  /** Closes the microphone and returns what was said. */
  finishListening(): Promise<Said>;
  /** Closes the microphone, forgets what was said, and stops reading aloud. */
  stopVoice(): Promise<void>;
  /** With the downloaded voice for its language, or else with one of the system. */
  readAloud(text: string): Promise<void>;
  downloadVoiceModel(modelId: string): Promise<void>;
  /** What has arrived is kept, to go on later. */
  cancelVoiceDownload(modelId: string): Promise<void>;
  /** Also deletes what a stopped download left. */
  removeVoiceModel(modelId: string): Promise<void>;
  /** In the background. The transcript becomes text of the file, with the time of each part. */
  transcribeFile(fileId: number, language: "en" | "hi"): Promise<void>;
  /** Null when this version comes without voice. */
  getTranscribing(): Promise<Transcribing | null>;
  /** Stops it or takes it out of the row. A transcript from before stays. */
  cancelTranscript(fileId: number): Promise<void>;
};
