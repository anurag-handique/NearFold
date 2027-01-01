import type { State } from "../../app/store";
import type { AddingModel } from "../../bridge/types";

export const STAGES = {
  downloading: "Downloading",
  copying: "Copying",
  waiting: "Waiting to be checked",
  checking: "Checking",
} as const;

export type Running = AddingModel & { kind: "ai" | "voice" };

/** Everything that is being downloaded or copied into Nearfold's folder now. */
export function running({ ai, voice }: Pick<State, "ai" | "voice">): Running[] {
  return [
    ...(ai?.adding ?? []).map((each) => ({ ...each, kind: "ai" as const })),
    ...(voice?.adding ?? []).map((each) => ({ ...each, kind: "voice" as const, stage: "downloading" as const })),
  ];
}

/** Rounded down, so that 100 is only said when everything is there. */
export function percent({ done, total }: { done: number; total: number }): number {
  return total > 0 ? Math.floor((Math.min(done, total) / total) * 100) : 0;
}
