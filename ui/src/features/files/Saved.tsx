import { ArrowLeft, Bookmark, BookmarkPlus, ChevronDown, List, Pencil, Plus, Trash2 } from "lucide-react";
import { useMemo, useState, type FormEvent } from "react";
import { useApp, useAppState, useSetting } from "../../app/context";
import type { Core } from "../../bridge/core";
import type { Root, SavedSearch, Sort } from "../../bridge/types";
import { Button, Line, Message, Panel } from "../../shared/controls";
import { Dialog } from "../../shared/Dialog";
import { FILE_TYPES } from "../../shared/file-types";
import { formatCount } from "../../shared/format";
import { MenuButton } from "../../shared/Menu";
import { lastPart } from "../../shared/paths";
import { useAnswer } from "../use-answer";
import { fromSaved, hasFilters, toQuery, toSaved, type FileSearch } from "./query";

const askSaved = (core: Core) => core.listSavedSearches();
const isEmpty = (search: FileSearch) => search.text.trim() === "" && !hasFilters(search);

/** "“invoice”, PDF documents, past 7 days". */
function describe(search: FileSearch, roots: readonly Root[]): string {
  const root = roots.find((each) => each.id === search.rootId);
  const parts = [
    search.inside && "Inside files",
    search.text.trim() && `“${search.text.trim()}”`,
    FILE_TYPES.find((type) => type.id === search.type)?.label,
    search.size?.label,
    search.date?.label,
    root && lastPart(root.displayPath),
  ];
  return parts.filter(Boolean).join(", ") || "All files";
}

type MenuProps = { search: FileSearch; onRun(search: FileSearch): void; onManage(): void };

/** Beside the filters: keep what is chosen now, or go back to something kept before. */
export function SavedMenu({ search, onRun, onManage }: MenuProps) {
  const { answer, retry } = useAnswer(askSaved);
  const [naming, setNaming] = useState(false);
  const saved = (answer ?? []).filter((each) => !each.folderGone);
  return (
    <>
      <MenuButton
        label="Saved searches"
        text="Saved"
        icon={ChevronDown}
        groups={[
          isEmpty(search) ? [] : [{ label: "Save this search…", icon: BookmarkPlus, onSelect: () => setNaming(true) }],
          saved.slice(0, 10).map((each) => ({
            label: each.name,
            icon: Bookmark,
            onSelect: () => onRun(fromSaved(each.search)),
          })),
          [{ label: "All saved searches", icon: List, onSelect: onManage }],
        ]}
      />
      {naming && <NameDialog search={search} onClose={() => setNaming(false)} onDone={retry} />}
    </>
  );
}

type SavedProps = { search: FileSearch; onRun(search: FileSearch): void; onClose(): void };

export function Saved({ search, onRun, onClose }: SavedProps) {
  const { store } = useApp();
  const { answer, problem, retry } = useAnswer(askSaved);
  const [dialog, setDialog] = useState<"new" | { rename: SavedSearch } | { remove: SavedSearch } | null>(null);
  const close = () => setDialog(null);
  const empty = isEmpty(search);
  return (
    <div className="page">
      <div className="spread">
        <div className="with-icon">
          <Button look="icon" icon={ArrowLeft} aria-label="Back to the files" onClick={onClose} />
          <h1>Saved searches</h1>
        </div>
        <Button icon={Plus} disabled={empty} onClick={() => setDialog("new")}>
          New saved search
        </Button>
      </div>
      <p className="muted">
        A saved search looks again each time, so its results are always current.
        {empty && " To save one, search or choose filters on the Files screen first."}
      </p>
      <Panel>
        {problem ? (
          <Message icon={Bookmark} tone="warning" title="This could not be read" text={problem}>
            <Button onClick={retry}>Try again</Button>
          </Message>
        ) : answer?.length === 0 ? (
          <Message icon={Bookmark} title="No saved searches yet" text="Searches you save are listed here." />
        ) : (
          answer?.map((each) => (
            <Row
              key={each.id}
              saved={each}
              onRun={onRun}
              onRename={() => setDialog({ rename: each })}
              onRemove={() => setDialog({ remove: each })}
            />
          ))
        )}
      </Panel>
      {dialog === "new" && <NameDialog search={search} onClose={close} onDone={retry} />}
      {dialog !== null && dialog !== "new" && "rename" in dialog && (
        <NameDialog saved={dialog.rename} onClose={close} onDone={retry} />
      )}
      {dialog !== null && dialog !== "new" && "remove" in dialog && (
        <Dialog title="Delete this saved search?" onClose={close}>
          <p>{`“${dialog.remove.name}” is taken off this list. No file is touched.`}</p>
          <div className="dialog-footer">
            <Button onClick={close}>Cancel</Button>
            <Button
              look="danger"
              onClick={() =>
                void store.attempt(async () => {
                  await store.core.deleteSavedSearch(dialog.remove.id);
                  close();
                  retry();
                })
              }
            >
              Delete
            </Button>
          </div>
        </Dialog>
      )}
    </div>
  );
}

type RowProps = {
  saved: SavedSearch;
  onRun(search: FileSearch): void;
  onRename(): void;
  onRemove(): void;
};

function Row({ saved, onRun, onRename, onRemove }: RowProps) {
  const { roots, texts } = useAppState();
  const search = useMemo(() => fromSaved(saved.search), [saved]);
  const unreadable = search.inside && !texts;
  const detail = saved.folderGone
    ? "Its folder is no longer in Nearfold, so it can’t be run."
    : unreadable
      ? "Text inside files can’t be searched right now."
      : describe(search, roots);
  return (
    <Line
      icon={Bookmark}
      title={saved.name}
      detail={
        <>
          {detail}
          {!saved.folderGone && !search.inside && <Count search={search} />}
        </>
      }
    >
      <Button look="icon" icon={Pencil} aria-label={`Rename ${saved.name}`} onClick={onRename} />
      <Button look="icon" icon={Trash2} aria-label={`Delete ${saved.name}`} onClick={onRemove} />
      {!saved.folderGone && !unreadable && (
        <Button look="link" aria-label={`Run ${saved.name}`} onClick={() => onRun(search)}>
          Run
        </Button>
      )}
    </Line>
  );
}

function Count({ search }: { search: FileSearch }) {
  const sort = useSetting("search.sort").value as Sort;
  const ask = useMemo(() => {
    const query = toQuery(search, sort);
    return (core: Core) => core.countFiles(query);
  }, [search, sort]);
  const { answer } = useAnswer(ask);
  return answer === null ? null : `, ${formatCount(answer, "file")}`;
}

type NameProps = { onClose(): void; onDone(): void } & ({ search: FileSearch } | { saved: SavedSearch });

/** Asks for a name, for a new saved search or another name for one. */
function NameDialog({ onClose, onDone, ...what }: NameProps) {
  const { store } = useApp();
  const { roots } = useAppState();
  const saved = "saved" in what ? what.saved : null;
  const [name, setName] = useState(saved?.name ?? "");
  const [problem, setProblem] = useState<string | null>(null);
  const onSubmit = (event: FormEvent) => {
    event.preventDefault();
    const task = "saved" in what
      ? store.core.renameSavedSearch(what.saved.id, name)
      : store.core.saveSearch(name, toSaved(what.search)).then(() => store.notify("info", "Search saved."));
    task.then(
      () => {
        onClose();
        onDone();
      },
      (error: unknown) => setProblem(store.explain(error).message),
    );
  };
  return (
    <Dialog title={saved ? "Rename saved search" : "Save this search"} onClose={onClose}>
      <form onSubmit={onSubmit}>
        {"search" in what && <p className="muted">{describe(what.search, roots)}</p>}
        <div className="fields">
          <label>
            Name
            <input value={name} maxLength={80} onChange={(event) => setName(event.target.value)} />
          </label>
        </div>
        <p className="problem" role="alert">
          {problem}
        </p>
        <div className="dialog-footer">
          <Button onClick={onClose}>Cancel</Button>
          <Button look="main" type="submit" disabled={name.trim() === ""}>
            {saved ? "Rename" : "Save"}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}
