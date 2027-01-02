import { Folder } from "lucide-react";
import { useEffect, useState } from "react";
import { useApp, useAppState, useFormats } from "../../app/context";
import { isOpen } from "../../app/store";
import type { Core } from "../../bridge/core";
import type { EmptyFolder } from "../../bridge/types";
import { Button, Line, Panel } from "../../shared/controls";
import { FileIcon } from "../../shared/file-types";
import { formatDate, formatSize } from "../../shared/format";
import { useAnswer } from "../use-answer";
import { Unreadable } from "./Storage";

const OLD_YEARS = 3;
const OLD_SHOWN = 100;

/** Asks for the largest files that have not changed since the same day three years ago. */
function askOld(core: Core) {
  const day = new Date();
  day.setFullYear(day.getFullYear() - OLD_YEARS);
  return core.searchFiles({
    text: "",
    modifiedBeforeMs: day.getTime(),
    sort: "size",
    descending: true,
    limit: OLD_SHOWN,
  });
}

/** Facts to look at. Nothing here is offered for deletion, and nothing is called safe to delete. */
export function OldAndEmpty() {
  return (
    <>
      <p className="muted">Old or unused does not mean safe to delete. Open the folder and decide.</p>
      <div className="columns old-columns">
        <EmptyFolders />
        <OldFiles />
      </div>
    </>
  );
}

function EmptyFolders() {
  const { store } = useApp();
  const { jobs } = useAppState();
  const busy = jobs.some(isOpen);
  const [folders, setFolders] = useState<readonly EmptyFolder[] | null>(null);
  const [cursor, setCursor] = useState<string | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [tries, setTries] = useState(0);
  // Each folder is looked at on the disk, so this runs again when jobs end, not while they run.
  useEffect(() => {
    let current = true;
    store.core.listEmptyFolders().then(
      (page) => {
        if (!current) return;
        setFolders(page.items);
        setCursor(page.nextCursor);
        setProblem(null);
      },
      (error: unknown) => current && setProblem(store.explain(error).message),
    );
    return () => {
      current = false;
    };
    // oxlint-disable-next-line react/exhaustive-effect-dependencies -- both run it again on purpose
  }, [store, busy, tries]);
  const more = (from: string) =>
    store.attempt(async () => {
      const page = await store.core.listEmptyFolders(from);
      setFolders([...(folders ?? []), ...page.items]);
      setCursor(page.nextCursor);
    });
  if (problem) return <Unreadable problem={problem} onRetry={() => setTries(tries + 1)} />;
  return (
    <Panel title="Empty folders">
      {!folders && <p className="panel-text muted">Looking for empty folders…</p>}
      {folders?.length === 0 && !cursor && <p className="panel-text muted">No empty folders were found.</p>}
      {folders?.map(({ id, displayPath }) => (
        <Line key={id} icon={Folder} title={<span className="path">{displayPath}</span>} detail="Nothing in it, not even hidden files">
          <Button
            look="link"
            aria-label={`Show ${displayPath}`}
            onClick={() => void store.attempt(() => store.core.revealFolder(id))}
          >
            Show
          </Button>
        </Line>
      ))}
      {cursor && (
        <div className="panel-text buttons">
          <Button onClick={() => void more(cursor)}>Look for more</Button>
        </div>
      )}
    </Panel>
  );
}

function OldFiles() {
  const { store } = useApp();
  const formats = useFormats();
  const { answer, problem, retry } = useAnswer(askOld);
  if (problem) return <Unreadable problem={problem} onRetry={retry} />;
  return (
    <Panel title={`Not changed in ${OLD_YEARS} years`}>
      {!answer && <p className="panel-text muted">Looking for old files…</p>}
      {answer?.items.length === 0 && <p className="panel-text muted">No files are that old.</p>}
      {answer?.nextCursor && <p className="panel-text muted">{`The ${OLD_SHOWN} largest.`}</p>}
      {answer?.items.map((file) => (
        <Line
          key={file.id}
          mark={<FileIcon large extension={file.extension} />}
          title={file.name}
          detail={
            <span title={file.displayFolder}>
              {`Modified ${formatDate(file.modifiedMs, formats)}, ${formatSize(file.size)}, in ${file.displayFolder}`}
            </span>
          }
        >
          {file.missing ? (
            <span className="small muted">Not connected</span>
          ) : (
            <Button
              look="link"
              aria-label={`Show ${file.name}`}
              onClick={() => void store.attempt(() => store.core.revealFile(file.id))}
            >
              Show
            </Button>
          )}
        </Line>
      ))}
    </Panel>
  );
}
