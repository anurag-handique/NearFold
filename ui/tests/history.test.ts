import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { KeptTalk } from "../src/bridge/types";
import { forget, historyOf, keep, keepForDays, type Turn } from "../src/features/ask/history";

const turn = (question: string, state = "answered") => ({ id: 1, question, state }) as unknown as Turn;
beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

function keeper(talks: readonly KeptTalk[]) {
  const core = { talks, getTalks: async () => core.talks, saveTalks: async (next: readonly KeptTalk[]) => void (core.talks = next) };
  return core;
}

test("earlier conversations come back, and new ones are saved beside them", async () => {
  const app = {};
  keep(app, 1, [turn("asked at once")]);
  const core = keeper([{ id: 1, at: 5, turns: [turn("of yesterday"), turn("cut off", "writing")] }]);
  const end = keepForDays(app, core);
  await vi.advanceTimersByTimeAsync(0);
  const { talks, open } = historyOf(app);
  expect(talks.map(({ id, turns }) => [id, turns[0]?.question])).toEqual([
    [2, "asked at once"],
    [1, "of yesterday"],
  ]);
  expect(open).toBe(2);
  expect(talks[1]?.turns[1]?.stopped).toBe(true);
  keep(app, 3, [turn("a third")]);
  await vi.advanceTimersByTimeAsync(1000);
  expect(core.talks.map(({ id }) => id)).toEqual([3, 2, 1]);
  forget(app, 1);
  await vi.advanceTimersByTimeAsync(1000);
  expect(core.talks.map(({ id }) => id)).toEqual([3, 2]);
  end();
  keep(app, 4, [turn("no longer kept")]);
  await vi.advanceTimersByTimeAsync(1000);
  expect(core.talks).toHaveLength(2);
});
