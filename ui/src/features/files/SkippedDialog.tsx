import { useEffect, useState } from "react";
import { api, errorOf } from "../../bridge/api";
import type { ScanError } from "../../bridge/types";
import { Dialog } from "../../shared/Dialog";
import { reasonText } from "../../shared/format";

type Props = { jobId: number; onClose: () => void };

export function SkippedDialog({ jobId, onClose }: Props) {
  const [items, setItems] = useState<ScanError[]>([]);
  const [next, setNext] = useState<string | null>(null);
  const [problem, setProblem] = useState("");

  async function loadMore(cursor: string) {
    try {
      const page = await api.listScanErrors(jobId, cursor);
      setItems((before) => [...before, ...page.items]);
      setNext(page.nextCursor);
    } catch (error) {
      setProblem(errorOf(error).message);
    }
  }
  useEffect(() => {
    api.listScanErrors(jobId).then(
      (page) => {
        setItems(page.items);
        setNext(page.nextCursor);
      },
      (error: unknown) => setProblem(errorOf(error).message),
    );
  }, [jobId]);

  return (
    <Dialog title="Skipped in this scan" onClose={onClose}>
      {problem && <p role="alert">{problem}</p>}
      <ul className="skipped">
        {items.map((item) => (
          <li key={item.id}>
            <span>{item.path || "The folder itself"}</span>
            <span className="muted">{reasonText(item.reason)}</span>
          </li>
        ))}
      </ul>
      <form method="dialog" className="dialog-buttons">
        {next && (
          <button type="button" onClick={() => void loadMore(next)}>
            Show more
          </button>
        )}
        <button type="submit">Close</button>
      </form>
    </Dialog>
  );
}
