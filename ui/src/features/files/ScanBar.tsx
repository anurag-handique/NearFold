import type { Root, ScanJob } from "../../bridge/types";
import { count, shortenPath } from "../../shared/format";

type Props = {
  job: ScanJob | null;
  roots: Root[];
  onPause: () => void;
  onResume: () => void;
  onCancel: () => void;
  onShowSkipped: () => void;
};

const ENDED: Partial<Record<ScanJob["state"], string>> = {
  completed: "Last scan finished",
  cancelled: "Last scan was cancelled. What it found is kept",
  failed: "Last scan could not be done. Earlier results are kept",
  interrupted: "Last scan was interrupted. Scan again to finish it",
};

export function ScanBar({ job, roots, onPause, onResume, onCancel, onShowSkipped }: Props) {
  if (!job) return <footer className="scan-bar muted">No scan yet</footer>;
  const active = job.state === "running" || job.state === "paused";
  const folder = roots.find((root) => root.id === job.rootId)?.displayPath ?? "";
  return (
    <footer className="scan-bar">
      <output>
        {active ? (job.state === "paused" ? "Paused" : "Scanning") : ENDED[job.state]}
        {": "}
        {count(job.filesSeen, "file")} checked
      </output>
      <span className="muted current" title={folder}>
        {shortenPath(folder, 60)}
        {active && job.currentFolder ? `  ${shortenPath(job.currentFolder, 40)}` : ""}
      </span>
      {job.errors > 0 && (
        <button type="button" className="quiet" onClick={onShowSkipped}>
          {count(job.errors, "item")} skipped
        </button>
      )}
      {active && (
        <>
          {job.state === "paused" ? (
            <button type="button" onClick={onResume}>
              Resume
            </button>
          ) : (
            <button type="button" onClick={onPause}>
              Pause
            </button>
          )}
          <button type="button" onClick={onCancel}>
            Cancel scan
          </button>
        </>
      )}
    </footer>
  );
}
