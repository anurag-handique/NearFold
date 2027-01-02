import { useCallback, useMemo } from "react";
import { useAppState, useSetting } from "../../app/context";
import type { Core } from "../../bridge/core";
import { useAnswer } from "../use-answer";
import { findAlerts, type Alert } from "./find-alerts";

const MB = 1024 * 1024;

/** What needs the person now. The size of the index is only asked for when there is a limit, and after work has ended. */
export function useAlerts(): Alert[] {
  const { roots, jobs } = useAppState();
  const limit = Number(useSetting("performance.indexLimit").value) * MB || null;
  const ask = useCallback(async (core: Core) => (limit ? { bytes: (await core.getPrivacyStatus()).indexBytes, limit } : null), [limit]);
  const { answer } = useAnswer(ask, true);
  return useMemo(() => findAlerts(roots, jobs, limit ? answer : null), [roots, jobs, limit, answer]);
}
