import { ArrowLeft, Archive as ArchiveIcon, ChevronRight, Folder, TriangleAlert } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useApp, useFormats } from "../../app/context";
import type { ArchivePage, ArchiveRow, FileRow } from "../../bridge/types";
import { Button, Message } from "../../shared/controls";
import { FileIcon } from "../../shared/file-types";
import { formatCount, formatDateTime, formatSize, type Formats } from "../../shared/format";
import { skipReason } from "../scan-text";

const NOTES: Record<NonNullable<ArchiveRow["note"]>, string> = {
  nested: "Not opened",
  password: "Needs a password",
  link: "A link",
  unsafe_name: "Unsafe name",
};

/** What is inside a ZIP or RAR file, one folder at a time. Nothing is unpacked, so nothing here can be opened. */
export function Archive({ file, onClose }: { file: FileRow; onClose(): void }) {
  const { store, showDialog } = useApp();
  const formats = useFormats();
  const [chosen, setChosen] = useState<ReadonlySet<string>>(new Set());
  const [folder, setFolder] = useState<readonly string[]>([]);
  const [page, setPage] = useState<ArchivePage | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  const place = folder.join("/");
  // These are only listed: the licence of UnRAR does not suit this app (D-22).
  const listOnly = file.extension === "rar";
  const type = listOnly ? "RAR" : "ZIP";

  // Opening a folder replaces the button that was pressed.
  // oxlint-disable-next-line react/exhaustive-effect-dependencies -- each folder starts here
  useEffect(() => heading.current?.focus(), [place]);
  useEffect(() => {
    let current = true;
    store.core.listArchive(file.id, place).then(
      (answer) => {
        if (!current) return;
        setPage(answer);
        setProblem(null);
      },
      (error: unknown) => current && setProblem(store.explain(error).message),
    );
    return () => {
      current = false;
    };
  }, [store, file.id, place]);

  const more = (cursor: string) =>
    store.attempt(async () => {
      const next = await store.core.listArchive(file.id, place, cursor);
      setPage((before) => (before ? { ...next, items: [...before.items, ...next.items] } : next));
    });

  const refused = page?.problem ? skipReason(page.problem) : null;
  const extract = () =>
    store.attempt(async () => {
      const plan = await store.core.planExtract(file.id, [...chosen]);
      if (plan) showDialog({ name: "extract", plan });
    });
  const choose = (path: string) => {
    const next = new Set(chosen);
    if (!next.delete(path)) next.add(path);
    setChosen(next);
  };
  return (
    <div className="archive">
      <div className="archive-head">
        <Button look="icon" icon={ArrowLeft} aria-label="Back to the files" onClick={onClose} />
        <div>
          <h1 ref={heading} tabIndex={-1}>
            {file.name}
          </h1>
          {page && !refused && (
            <p className="muted">
              {`${formatCount(page.files, "file")}, ${formatSize(page.size)} unpacked, ${formatSize(file.size)} as a ${type}. Listed without extracting.`}
            </p>
          )}
        </div>
        {page && !refused && page.files > 0 && !listOnly && (
          <Button look="main" className="archive-extract" onClick={() => void extract()}>
            {chosen.size > 0 ? `Extract ${formatCount(chosen.size, "item")}…` : "Extract all…"}
          </Button>
        )}
      </div>
      {problem ? (
        <Message icon={TriangleAlert} tone="warning" title="This file could not be listed" text={problem} />
      ) : refused ? (
        <Message icon={TriangleAlert} tone="warning" title="This file was not listed" text={`${refused[0]}. ${refused[1]}.`} />
      ) : !page ? (
        <p className="muted">Reading the list…</p>
      ) : (
        <>
          {folder.length > 0 && (
            <nav className="crumbs" aria-label={`Place in the ${type} file`}>
              {[file.name, ...folder].map((name, depth) => (
                // The same name can come twice, at another depth.
                // oxlint-disable-next-line react/no-array-index-key
                <span key={depth}>
                  {depth > 0 && <ChevronRight className="icon" aria-hidden />}
                  {depth === folder.length ? (
                    <span aria-current="location">{name}</span>
                  ) : (
                    <Button look="link" onClick={() => setFolder(folder.slice(0, depth))}>
                      {name}
                    </Button>
                  )}
                </span>
              ))}
            </nav>
          )}
          {page.items.length === 0 ? (
            <Message icon={ArchiveIcon} title="Nothing in here" text={`This folder of the ${type} file is empty.`} />
          ) : (
            <Items
              page={page}
              formats={formats}
              chosen={listOnly ? null : chosen}
              pathOf={(name) => [...folder, name].join("/")}
              onChoose={choose}
              onFolder={(name) => setFolder([...folder, name])}
            />
          )}
          {page.nextCursor && (
            <div className="buttons">
              <Button onClick={() => void more(page.nextCursor ?? "")}>Show more</Button>
            </div>
          )}
          {(page.nested || !page.complete) && (
            <p className="small muted with-icon">
              <TriangleAlert className="icon" aria-hidden />
              {page.complete ? "" : listOnly ? "This is one part of a larger archive, and only this part is listed. " : "The list is not complete. "}
              {page.nested && `This ${type} file holds other archives. Nested archives are not opened.`}
            </p>
          )}
        </>
      )}
    </div>
  );
}

type ItemsProps = {
  page: ArchivePage;
  formats: Formats;
  /** None when nothing can be taken out. */
  chosen: ReadonlySet<string> | null;
  pathOf(name: string): string;
  onChoose(path: string): void;
  onFolder(name: string): void;
};

function Items({ page, formats, chosen, pathOf, onChoose, onFolder }: ItemsProps) {
  return (
    <table className={`list list-archive${chosen ? "" : " list-only"}`}>
      <thead>
        <tr>
          {chosen && (
            <th scope="col">
              <span className="hidden">Chosen</span>
            </th>
          )}
          <th scope="col">Name</th>
          <th scope="col">
            <span className="hidden">Note</span>
          </th>
          <th scope="col" className="end">
            Size
          </th>
          <th scope="col" className="end">
            Modified
          </th>
        </tr>
      </thead>
      <tbody>
        {page.items.map((item, index) => (
          // An archive can hold two items with the same name.
          // oxlint-disable-next-line react/no-array-index-key
          <tr key={index}>
            {chosen && (
              <td>
                <input
                  type="checkbox"
                  aria-label={`Extract ${item.name}`}
                  checked={chosen.has(pathOf(item.name))}
                  onChange={() => onChoose(pathOf(item.name))}
                />
              </td>
            )}
            <td>
              {item.folder ? (
                <button type="button" className="cell-name" title={item.name} onClick={() => onFolder(item.name)}>
                  <Folder className="icon" aria-hidden />
                  <span className="cut">{item.name}</span>
                </button>
              ) : (
                <span className="cell-name" title={item.name}>
                  <FileIcon extension={item.extension} />
                  <span className="cut">{item.name}</span>
                </span>
              )}
            </td>
            <td className="small muted">{item.note ? NOTES[item.note] : item.folder && formatCount(item.files, "file")}</td>
            <td className="end">{formatSize(item.size)}</td>
            <td className="end">{formatDateTime(packedAt(item.modified), formats)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

/** Archives can hold dates that do not exist. */
function packedAt(modified: string | null): number | null {
  const ms = modified === null ? Number.NaN : new Date(modified).getTime();
  return Number.isNaN(ms) ? null : ms;
}
