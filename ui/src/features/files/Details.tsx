import { X } from "lucide-react";
import { Fragment, useEffect, useState } from "react";
import { useApp, useFormats } from "../../app/context";
import type { FileDetails, FileRow } from "../../bridge/types";
import { Button } from "../../shared/controls";
import { FileIcon, fileTypeName } from "../../shared/file-types";
import { formatCount, formatDateTime, formatSize } from "../../shared/format";
import { pathParts } from "../../shared/paths";
import { useFileActions } from "./use-file-actions";

/** Holding an arrow key passes many files. Only the one it stops on is worth asking about. */
const SETTLE_MS = 80;

export function Details({ file, onClose }: { file: FileRow; onClose: (() => void) | undefined }) {
  const { store, openStorage } = useApp();
  const formats = useFormats();
  const actions = useFileActions();
  const [details, setDetails] = useState<FileDetails | null>(null);
  const [inside, setInside] = useState<string | null>(null);
  const readable = !file.missing && !file.cloudOnly;
  useEffect(() => {
    let current = true;
    const timer = setTimeout(() => {
      // Without the answer, the pane still shows everything the list knows.
      store.core.getFile(file.id).then(
        (answer) => current && setDetails(answer),
        () => undefined,
      );
      if (!readable) return;
      store.core.getUnexpectedType(file.id).then(
        (answer) => current && setInside(answer),
        () => undefined,
      );
    }, SETTLE_MS);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [store, file.id, readable]);

  const openable = details?.openable ?? true;
  return (
    <aside className="panel details" aria-label="Details">
      <header>
        <FileIcon large extension={file.extension} />
        <h2>{file.name}</h2>
        {onClose && <Button look="icon" icon={X} aria-label="Close details" onClick={onClose} />}
      </header>
      <div className="buttons">
        {openable && (
          <Button look="main" disabled={file.missing || file.cloudOnly} onClick={() => void actions.open(file)}>
            Open
          </Button>
        )}
        <Button disabled={file.missing} onClick={() => void actions.reveal(file)}>
          Show in folder
        </Button>
      </div>
      {!openable && <p className="small muted">Programs, scripts and unclear file types can only be shown in their folder.</p>}
      {file.missing && <p className="small muted">Its drive is not connected, so it can’t be opened.</p>}
      {file.cloudOnly && <p className="small muted">Stored only in the cloud. Nearfold does not open it, because that would download it.</p>}
      <dl>
        <dt>Type</dt>
        <dd>
          {fileTypeName(file.extension)}
          {inside && (
            <span className="details-note">
              {`Its contents are of another type: ${inside === "exe" ? "a program" : fileTypeName(inside)}.`}
            </span>
          )}
        </dd>
        <dt>Size</dt>
        <dd>{formatSize(file.size)}</dd>
        <dt>Modified</dt>
        <dd>{formatDateTime(file.modifiedMs, formats)}</dd>
        {details && (
          <>
            <dt>Created</dt>
            <dd>{formatDateTime(details.createdMs, formats)}</dd>
          </>
        )}
        {details && details.copies > 0 && (
          <>
            <dt>Copies</dt>
            <dd>
              {`${formatCount(details.copies, "exact copy", "exact copies")} `}
              <Button look="link" onClick={() => openStorage("duplicates")}>
                Show copies
              </Button>
            </dd>
          </>
        )}
        <dt>Folder</dt>
        <dd>
          {pathParts(file.displayFolder).map(({ text, start }) => (
            <Fragment key={start}>
              {text}
              <wbr />
            </Fragment>
          ))}
        </dd>
      </dl>
    </aside>
  );
}
