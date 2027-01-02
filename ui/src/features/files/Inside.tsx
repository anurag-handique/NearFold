// The list is one control with places in it, which <select> cannot show.
/* oxlint-disable jsx-a11y/prefer-tag-over-role */
import { FileSearch as FileSearchIcon, History, RefreshCw, TextSearch, TriangleAlert } from "lucide-react";
import { useCallback, useMemo, useState, type KeyboardEvent } from "react";
import { useNarrow } from "../../app/appearance";
import { useSayFound } from "../../app/found";
import { useApp, useAppState, useKeys, useSetting } from "../../app/context";
import { DetailsSplitter } from "../../app/panel-sizes";
import { pressed } from "../../app/shortcuts";
import type { ContentHit } from "../../bridge/types";
import { Button, Message } from "../../shared/controls";
import { FileIcon } from "../../shared/file-types";
import { formatCount } from "../../shared/format";
import { Details } from "./Details";
import type { ListProps } from "./Files";
import { Filters, WhereToSearch } from "./Filters";
import { MarkedText } from "./MarkedText";
import { placeName } from "./places";
import { NO_FILTERS, hasFilters, toQuery } from "./query";
import { SavedMenu } from "./Saved";
import { useFileActions } from "./use-file-actions";
import { useSearchChoices } from "./use-list";
import { useResults } from "./use-results";

/** What is not looked at, by the choice for scanned pages. */
const NOT_READ = {
  none: "Pictures of text are not read.",
  off: "Scanned pages are not read. You can switch that on in Settings, under Search.",
  on: "Photos are not read, only scanned pages in PDFs. You can switch that on in Settings, under Search.",
  photos: "Text in photos can be found when it is large and sharp enough.",
};

const optionId = (hit: ContentHit) => `hit-${hit.id}`;

type InsideProps = ListProps & { /** Look for documents that are about the text, whatever their words. */ byMeaning?: boolean };

/** Places inside documents where the text was found, the best match first. */
export function Inside({ byMeaning = false, split = false, active = true, search, onChange, overlay, onOverlay, tableRef, onLookInside, onManageSaved, onRecent }: InsideProps) {
  const { store, openSettings } = useApp();
  const { jobs, texts, meaning } = useAppState();
  const pane = useSetting("appearance.detailsPane");
  const on = useSetting("search.contents").value === "on";
  const languages = useSetting("scan.ocr").value;
  const photos = useSetting("scan.photos").value === "on";
  const scans = !texts?.scans ? "none" : languages === "off" ? "off" : photos ? "photos" : "on";
  const narrow = useNarrow() || split;
  const actions = useFileActions();
  const { keys } = useKeys();
  const limit = useSearchChoices().limit;
  const query = useMemo(() => toQuery({ ...search, order: null }, "relevance", limit === undefined ? {} : { limit }), [search, limit]);
  const { rows, text, more, error, outdated, slow, loadMore, retry } = useResults(
    query,
    byMeaning ? store.core.searchMeaning : store.core.searchContents,
  );
  const [selectedId, setSelectedId] = useState<number | null>(null);

  useSayFound(
    active && rows && text.trim()
      ? `${more ? "First " : ""}${formatCount(rows.length, "result")} found for “${text.trim()}”`
      : "",
  );
  const at = Math.max(rows?.findIndex((hit) => hit.id === selectedId) ?? 0, 0);
  const selected = rows?.[at];
  const goTo = useCallback((hit: ContentHit | undefined) => {
    if (!hit) return;
    setSelectedId(hit.id);
    document.getElementById(optionId(hit))?.scrollIntoView?.({ block: "nearest" });
  }, []);
  function onKeyDown(event: KeyboardEvent) {
    if (!selected || !rows || event.altKey) return;
    const move: Record<string, number> = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: rows.length - 1 };
    const next = move[event.key];
    if (next !== undefined && !event.ctrlKey) goTo(rows[next]);
    else if (pressed(event) === keys.reveal) void actions.reveal(selected.file);
    else if (event.key === "Enter" && !event.ctrlKey) void actions.open(selected.file);
    else return;
    event.preventDefault();
  }

  const reading = jobs.some((job) => job.kind === "texts" && (job.state === "running" || job.state === "queued"));
  const waiting = byMeaning && meaning ? meaning.documents - meaning.ready : 0;
  const showPane = selected !== undefined && (narrow ? overlay && active : pane.value === "on");
  return (
    <div className="files" data-pane={showPane ? "wide" : undefined} data-overlay={(showPane && narrow) || undefined}>
      <h1 className="hidden">Files</h1>
      <div className="files-main">
        <div className="filters">
          <WhereToSearch search={search} onChange={onChange} />
          <Filters search={search} onChange={onChange} />
          <span className="filters-end">
            <output className="small muted">
              {on && rows && text.trim() && `${more ? "First " : ""}${formatCount(rows.length, "place")}, ${byMeaning ? "closest" : "best match"} first`}
            </output>
            {outdated && (
              <Button small icon={RefreshCw} title="The index has changed since this list was made" onClick={retry}>
                Update list
              </Button>
            )}
            <Button small icon={History} onClick={onRecent}>
              Recent
            </Button>
            <SavedMenu search={search} onRun={onChange} onManage={onManageSaved} />
          </span>
        </div>
        {!on ? (
          <Message
            icon={TextSearch}
            title="Search inside your files"
            text="Neofile can read the text of your documents, so that you find them by what is in them. A copy of the text is kept in the index on this PC. The index is not encrypted."
          >
            <Button look="main" onClick={() => void store.setContents(true)}>
              Read my documents
            </Button>
          </Message>
        ) : byMeaning && !(meaning?.on && meaning.model) ? (
          <Message
            icon={TextSearch}
            title="Search by meaning is not ready"
            text={
              meaning?.on
                ? "It needs a model file, which you add in Settings."
                : "Switch it on in Settings to find documents by what they are about."
            }
          >
            <Button look="main" onClick={() => openSettings("ai")}>
              Open AI settings
            </Button>
          </Message>
        ) : error ? (
          <Message icon={TriangleAlert} tone="warning" title="The search did not work" text={error.message}>
            <Button onClick={retry}>Try again</Button>
          </Message>
        ) : rows === null ? (
          slow && (
            <p className="muted" role="status">
              {byMeaning ? "Searching… The first search opens the model, which takes some seconds." : "Searching…"}
            </p>
          )
        ) : rows.length > 0 ? (
          <div
            // A new search starts at the top.
            key={text}
            ref={tableRef}
            className="hits"
            role="listbox"
            aria-label="Places inside files"
            aria-activedescendant={selected && optionId(selected)}
            tabIndex={0}
            onKeyDown={onKeyDown}
          >
            {rows.map((hit) => (
              // The keyboard is handled once for the whole list, above.
              // oxlint-disable-next-line jsx-a11y/click-events-have-key-events
              <div
                key={hit.id}
                id={optionId(hit)}
                role="option"
                tabIndex={-1}
                aria-selected={hit === selected}
                className="hit"
                onClick={() => {
                  setSelectedId(hit.id);
                  if (narrow) onOverlay(true);
                }}
                onDoubleClick={() => void actions.open(hit.file)}
              >
                <FileIcon extension={hit.file.extension} />
                <span className="cut" title={hit.file.displayFolder}>
                  {hit.file.name}
                </span>
                <span className="small muted cut">{placeName(hit.place)}</span>
                <p>
                  <MarkedText parts={hit.snippet} />
                </p>
              </div>
            ))}
          </div>
        ) : text.trim() ? (
          <Message
            icon={FileSearchIcon}
            title={
              byMeaning ? `No document seems to be about “${text.trim()}”` : `“${text.trim()}” was not found inside your files`
            }
            text={
              byMeaning
                ? waiting > 0
                  ? `${formatCount(waiting, "document")} can’t be found this way yet, so more may appear later.`
                  : "Describe it in other words, or search inside files for exact words."
                : reading
                ? "Documents are still being read, so it may appear later."
                : `Put words in quotation marks to find them next to each other. ${NOT_READ[scans]}`
            }
          >
            {hasFilters(search) && <Button onClick={() => onChange(NO_FILTERS)}>Clear filters</Button>}
          </Message>
        ) : (
          <Message
            icon={TextSearch}
            title="Search inside your files"
            text={
              byMeaning
                ? `Type what a document is about. Its words can be different. ${formatCount(meaning?.ready ?? 0, "document")} can be found this way.`
                : `Type words or a “phrase in quotation marks”. The text of ${formatCount(texts?.read ?? 0, "document")} can be searched.`
            }
          />
        )}
        {more && (
          <div className="buttons">
            <Button onClick={loadMore}>Show more</Button>
          </div>
        )}
      </div>
      {showPane && <DetailsSplitter />}
      {showPane && selected && (
        <Details
          key={selected.id}
          file={selected.file}
          found={{ text: byMeaning ? "" : text, passageId: selected.id }}
          onLookInside={onLookInside}
          onClose={narrow ? () => onOverlay(false) : undefined}
        />
      )}
    </div>
  );
}
