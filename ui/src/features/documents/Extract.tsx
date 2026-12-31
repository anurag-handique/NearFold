import { useEffect, useRef, useState } from "react";
import { useApp } from "../../app/context";
import type { ExtractPlan, ExtractReport, SkippedItem } from "../../bridge/documents";
import { toAppError } from "../../bridge/core";
import { Button, Progress } from "../../shared/controls";
import { Dialog } from "../../shared/Dialog";
import { formatCount, formatSize } from "../../shared/format";

const REASONS: Record<string, string> = {
  unsafe_name: "has a name that could leave the folder",
  link: "is a link",
  password: "needs a password",
  same_name: "would have the same name as another",
  exists: "something with this name is already there",
  blocked: "a folder on the way is in the way",
  too_long: "has a name that is too long",
  damaged: "is damaged, or packed in an unsupported way",
  not_written: "could not be written",
  disk_full: "did not fit on the drive",
};

const STOPPED: Record<string, string> = {
  cancelled: "You stopped it. The files written before are kept.",
  disk_full: "The drive is full. The files written before are kept.",
  changed: "The ZIP file changed while it was read, so check the files.",
};

/** The plan, then the progress, then what happened. */
export function Extract({ plan, onClose }: { plan: ExtractPlan; onClose(): void }) {
  const { store } = useApp();
  const [busy, setBusy] = useState(false);
  const [share, setShare] = useState<number | undefined>(undefined);
  const [report, setReport] = useState<ExtractReport | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const open = useRef(true);
  useEffect(() => {
    open.current = true;
    return () => {
      open.current = false;
    };
  }, []);
  useEffect(() => {
    if (!busy) return;
    const timer = setInterval(() => {
      store.core.getExtractProgress().then(
        (now) => now && open.current && setShare(now.total > 0 ? now.bytes / now.total : undefined),
        () => undefined,
      );
    }, 300);
    return () => clearInterval(timer);
  }, [store, busy]);

  const stop = () => void store.attempt(() => store.core.cancelExtract());
  const close = () => {
    if (busy) stop();
    else onClose();
  };
  const approve = async () => {
    setBusy(true);
    setProblem(null);
    try {
      const done = await store.core.approveExtract(plan.id);
      if (open.current) setReport(done);
    } catch (error) {
      if (open.current) setProblem(toAppError(error).message);
    }
    if (open.current) setBusy(false);
  };

  return (
    <Dialog wide title={report ? "Extracted" : `Extract ${formatCount(plan.files, "file")}?`} onClose={close}>
      {report ? (
        <>
          <p>{`${formatCount(report.files, "file")} written to ${report.folder}`}</p>
          {report.stopped && <p className="muted">{STOPPED[report.stopped] ?? "It ended early, so check the files."}</p>}
          {report.unmarked > 0 && (
            <p className="muted">{`${formatCount(report.unmarked, "file")} could not be marked as coming from the internet.`}</p>
          )}
          <Skipped items={report.failed} count={report.failedCount} what="Not written" />
        </>
      ) : (
        <>
          <p>{`To a new folder: ${plan.folder}`}</p>
          <p className="muted">{`${formatSize(plan.size)}. Existing files are never replaced. Nothing inside the ZIP file is run.`}</p>
          <Skipped items={plan.skipped} count={plan.skippedCount} what="Will be left out" />
          {busy && <Progress label="Extracting" paused={false} share={share} />}
        </>
      )}
      <p className="problem" role="alert">
        {problem}
      </p>
      <div className="dialog-footer">
        {report ? (
          <>
            <Button onClick={() => void store.attempt(() => store.core.revealExtracted())}>Show folder</Button>
            <Button look="main" onClick={onClose}>
              Done
            </Button>
          </>
        ) : (
          <>
            <Button onClick={() => (busy ? stop() : onClose())}>{busy ? "Stop" : "Cancel"}</Button>
            <Button look="main" disabled={busy || plan.files === 0} onClick={() => void approve()}>
              Extract
            </Button>
          </>
        )}
      </div>
    </Dialog>
  );
}

function Skipped({ items, count, what }: { items: SkippedItem[]; count: number; what: string }) {
  if (count === 0) return null;
  return (
    <details className="skipped">
      <summary>{`${what}: ${formatCount(count, "item")}`}</summary>
      <ul>
        {items.map((item, at) => (
          // Two items of a ZIP can have the same name.
          // oxlint-disable-next-line react/no-array-index-key
          <li key={at}>
            {item.name || "An item"} {REASONS[item.reason] ?? "was left out"}
          </li>
        ))}
      </ul>
    </details>
  );
}
