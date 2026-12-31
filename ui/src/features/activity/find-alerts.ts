import type { Root, ScanJob } from "../../bridge/types";

export type Alert =
  | { kind: "away"; root: Root }
  /** The newest job of its kind stopped before its end, and not because the person asked. */
  | { kind: "scan"; root: Root; job: ScanJob }
  | { kind: "copies" | "texts" | "meaning"; job: ScanJob };

const stopped = (job: ScanJob) => job.state === "failed" || job.state === "interrupted";

/** What needs the person, from what is known now. An alert goes away by itself once its cause is gone. */
export function findAlerts(roots: readonly Root[], jobs: readonly ScanJob[]): Alert[] {
  const alerts: Alert[] = [];
  for (const root of roots) {
    const job = jobs.find((each) => each.kind === "scan" && each.rootId === root.id);
    if (root.status === "unavailable") alerts.push({ kind: "away", root });
    else if (job && stopped(job)) alerts.push({ kind: "scan", root, job });
  }
  for (const kind of ["copies", "texts", "meaning"] as const) {
    const job = jobs.find((each) => each.kind === kind);
    if (job && stopped(job)) alerts.push({ kind, job });
  }
  return alerts;
}
