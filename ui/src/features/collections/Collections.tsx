import { ArrowLeft, Bookmark, FileDown, FolderOpen, Pencil, Plus, Star, StickyNote, Tag, Trash2, X } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { useApp, useFormats } from "../../app/context";
import type { Core } from "../../bridge/core";
import type { FileGroup, GroupFile, Page } from "../../bridge/types";
import { Button, Message } from "../../shared/controls";
import { FileIcon } from "../../shared/file-types";
import { formatCount, formatDate } from "../../shared/format";
import { MAX_TAG, TAG_RULE, onlyLetters } from "../../shared/tags";
import { Confirm } from "../dialogs/Confirm";
import { NameDialog } from "../dialogs/NameDialog";
import { useFileActions } from "../files/use-file-actions";
import { useAnswer } from "../use-answer";

const askGroups = (core: Core) => core.listGroups();
const title = ({ kind, name }: FileGroup) => (kind === "tag" ? `Tag: ${name}` : name);

const ICONS = { tag: Tag, collection: Bookmark, bookmarks: Star, notes: StickyNote };

/** Bookmarks, notes, tags and collections. They only list files, which stay where they are. */
export function Collections() {
  const { store } = useApp();
  const { answer, problem, retry } = useAnswer(askGroups);
  const [openId, setOpenId] = useState<number | null>(null);
  const [naming, setNaming] = useState(false);
  const open = answer?.find(({ id }) => id === openId);
  if (open) return <Group key={open.id} group={open} onClose={() => setOpenId(null)} />;
  return (
    <div className="page">
      <div className="spread">
        <div>
          <h1>Collections</h1>
          <p className="muted">Grouping never moves your files.</p>
        </div>
        <Button look="main" icon={Plus} onClick={() => setNaming(true)}>
          New collection
        </Button>
      </div>
      {problem ? (
        <Message icon={Bookmark} tone="warning" title="This could not be read" text={problem}>
          <Button onClick={retry}>Try again</Button>
        </Message>
      ) : answer?.length === 0 ? (
        <Message
          icon={Bookmark}
          title="No collections or tags yet"
          text="A collection brings files from different folders together. To add a file, give it a tag or write a note about it, right-click it on the Files screen."
        />
      ) : (
        <ul className="cards">
          {answer?.map((group) => {
            const Icon = ICONS[group.kind];
            return (
              <li key={group.id}>
                <button type="button" className="panel card" onClick={() => setOpenId(group.id)}>
                  <Icon className="icon" aria-hidden />
                  <span className="line-text">
                    <span className="cut">{title(group)}</span>
                    <span className="small muted">{formatCount(group.files, "file")}</span>
                  </span>
                </button>
              </li>
            );
          })}
        </ul>
      )}
      {naming && (
        <NameDialog
          title="New collection"
          action="Create"
          save={(name) => store.core.addGroup("collection", name)}
          onDone={store.libraryChanged}
          onClose={() => setNaming(false)}
        />
      )}
    </div>
  );
}

function Group({ group, onClose }: { group: FileGroup; onClose(): void }) {
  const { store, go, showDialog } = useApp();
  const formats = useFormats();
  const actions = useFileActions();
  const [later, setLater] = useState<{ first: Page<GroupFile>; pages: Page<GroupFile>[] } | null>(null);
  const [dialog, setDialog] = useState<"rename" | "delete" | null>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  // Opening it replaces the button that was pressed.
  useEffect(() => heading.current?.focus(), []);
  const ask = useCallback((core: Core) => core.listGroupFiles(group.id), [group.id]);
  const { answer: first, problem, retry } = useAnswer(ask);
  // Pages after the first belong to the list they were read from.
  const pages = first ? [first, ...(later?.first === first ? later.pages : [])] : [];
  const files = pages.flatMap(({ items }) => items);
  const cursor = pages.at(-1)?.nextCursor;
  const more = () =>
    store.attempt(async () => {
      if (!first || !cursor) return;
      const next = await store.core.listGroupFiles(group.id, cursor);
      setLater({ first, pages: [...pages.slice(1), next] });
    });
  // Bookmarks and notes are lists that are there by themselves.
  const own = group.kind === "tag" || group.kind === "collection";
  const what = group.kind === "bookmarks" ? "list" : group.kind;
  return (
    <div className="page">
      <div className="spread">
        <div className="archive-head">
          <Button look="icon" icon={ArrowLeft} aria-label="Back to Collections" onClick={onClose} />
          <div>
            <h1 ref={heading} tabIndex={-1}>
              {title(group)}
            </h1>
            <p className="muted">{formatCount(group.files, "file")}</p>
          </div>
        </div>
        {own && (
          <div className="buttons">
            <Button icon={FileDown} onClick={() => showDialog({ name: "exportReport", group })}>
              Export report
            </Button>
            <Button icon={Pencil} onClick={() => setDialog("rename")}>
              Rename
            </Button>
            <Button icon={Trash2} onClick={() => setDialog("delete")}>{`Delete ${what}`}</Button>
          </div>
        )}
      </div>
      {problem ? (
        <Message icon={Bookmark} tone="warning" title="This could not be read" text={problem}>
          <Button onClick={retry}>Try again</Button>
        </Message>
      ) : first && files.length === 0 ? (
        <Message
          icon={FolderOpen}
          title="No files here"
          text="To add one, right-click it on the Files screen and choose Tags, collections and note."
        >
          <Button onClick={() => go("files")}>Go to Files</Button>
        </Message>
      ) : (
        first && (
          <table className="list list-group">
            <thead>
              <tr>
                <th scope="col">File</th>
                <th scope="col">Folder</th>
                <th scope="col">{group.kind === "notes" ? "Changed" : "Added"}</th>
                <th scope="col">
                  <span className="hidden">Actions</span>
                </th>
              </tr>
            </thead>
            <tbody>
              {files.map(({ file, addedMs, note }) => (
                <tr key={file.id}>
                  <td>
                    <button
                      type="button"
                      className="cell-name"
                      title={`Open ${file.name}`}
                      disabled={file.missing || file.cloudOnly}
                      onClick={() => void actions.open(file)}
                    >
                      <FileIcon extension={file.extension} />
                      <span className="cut">{file.name}</span>
                    </button>
                    {group.kind === "notes" && <p className="small muted note">{note}</p>}
                  </td>
                  <td className="muted">
                    <span className="cut" title={file.displayFolder}>
                      {file.displayFolder}
                    </span>
                  </td>
                  <td>{formatDate(addedMs, formats)}</td>
                  <td className="end">
                    <Button
                      look="icon"
                      icon={FolderOpen}
                      aria-label={`Show ${file.name} in folder`}
                      disabled={file.missing}
                      onClick={() => void actions.reveal(file)}
                    />
                    {group.kind === "notes" ? (
                      <Button
                        look="icon"
                        icon={Pencil}
                        aria-label={`Change the note of ${file.name}`}
                        onClick={() => showDialog({ name: "grouping", file })}
                      />
                    ) : (
                      <Button
                        look="icon"
                        icon={X}
                        aria-label={`Take ${file.name} out of this ${what}`}
                        onClick={() =>
                          void store.attempt(async () => {
                            await store.core.takeOutOfGroup(group.id, file.id);
                            store.libraryChanged();
                          })
                        }
                      />
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )
      )}
      {cursor && (
        <div className="buttons">
          <Button onClick={() => void more()}>Show more</Button>
        </div>
      )}
      {dialog === "rename" && (
        <NameDialog
          title={`Rename ${what}`}
          action="Rename"
          name={group.name}
          {...(group.kind === "tag" && { only: { keep: onlyLetters, rule: TAG_RULE, max: MAX_TAG } })}
          save={(name) => store.core.renameGroup(group.id, name)}
          onDone={store.libraryChanged}
          onClose={() => setDialog(null)}
        />
      )}
      {dialog === "delete" && (
        <Confirm
          title={`Delete this ${what}?`}
          text={`“${group.name}” is taken off its files. The files themselves stay where they are.`}
          action={`Delete ${what}`}
          run={async () => {
            await store.core.deleteGroup(group.id);
            store.libraryChanged();
          }}
          onClose={() => setDialog(null)}
        />
      )}
    </div>
  );
}
