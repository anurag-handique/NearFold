import { Archive, Copy, Download, HardDrive, Lightbulb } from "lucide-react";
import { useCallback, useState } from "react";
import { useApp, useAppState, useFormats } from "../../app/context";
import type { Core } from "../../bridge/core";
import type { Page, Suggestion, SuggestionEntry, SuggestionKind } from "../../bridge/types";
import { Button, Line, Message, Panel } from "../../shared/controls";
import { formatCount, formatDate, formatSize } from "../../shared/format";
import { useAnswer } from "../use-answer";
import { Unreadable } from "./Storage";

export const ICONS = {
  downloads: Download,
  extraCopies: Copy,
  archive: Archive,
  backup: HardDrive,
};
const askSuggestions = (core: Core) => core.listSuggestions();
const kindOf = (each: Suggestion): SuggestionKind =>
  each.kind === "backup" ? { kind: each.kind, folder: each.folder } : { kind: each.kind };

/** Places worth a look, each with its reason. Nothing here can move or delete a file. */
export function Suggestions() {
  const { go, openStorage } = useApp();
  const { organise } = useAppState();
  const { answer, problem, retry } = useAnswer(askSuggestions);
  const [open, setOpen] = useState<string | null>(null);
  if (problem) return <Unreadable problem={problem} onRetry={retry} />;
  if (!answer) return <p className="muted">Looking for suggestions…</p>;
  if (answer.length === 0) {
    return (
      <Panel>
        <Message
          icon={Lightbulb}
          title="Nothing to suggest"
          text="Neofile looks for old downloads, exact copies, folders without changes and files without a copy."
        />
      </Panel>
    );
  }
  return (
    <>
      <p className="muted">
        These are places to look at. Neofile moves and deletes nothing here, and does not know what you still need.
      </p>
      <Panel>
        {answer.map((each) => {
          const key = JSON.stringify(kindOf(each));
          const shown = open === key;
          return (
            <div key={key}>
              <Line
                icon={ICONS[each.kind]}
                title={each.title}
                detail={`${each.reason} ${formatCount(each.files, "file")}, ${formatSize(each.bytes)}.`}
              >
                {each.kind === "downloads" && organise && (
                  <Button small onClick={() => go("organise")}>
                    Organise
                  </Button>
                )}
                {each.kind === "extraCopies" ? (
                  <Button small aria-label="Review extra copies" onClick={() => openStorage("duplicates")}>
                    Review
                  </Button>
                ) : (
                  <Button
                    small
                    aria-expanded={shown}
                    aria-label={`${shown ? "Hide" : "Review"}: ${each.title}`}
                    onClick={() => setOpen(shown ? null : key)}
                  >
                    {shown ? "Hide" : "Review"}
                  </Button>
                )}
              </Line>
              {shown && <Entries of={key} />}
            </div>
          );
        })}
      </Panel>
    </>
  );
}

/** `of` is a suggestion's kind as text, so that it stays the same from one render to the next. */
function Entries({ of }: { of: string }) {
  const { store } = useApp();
  const formats = useFormats();
  const [later, setLater] = useState<{
    first: Page<SuggestionEntry>;
    pages: Page<SuggestionEntry>[];
  } | null>(null);
  const ask = useCallback((core: Core) => core.listSuggestionItems(JSON.parse(of) as SuggestionKind), [of]);
  const { answer: first, problem, retry } = useAnswer(ask);
  const { kind } = JSON.parse(of) as SuggestionKind;
  const folders = kind === "archive";
  if (problem) return <Unreadable problem={problem} onRetry={retry} />;
  if (!first) return <p className="change-items muted">Reading the list…</p>;
  // Pages after the first belong to the list they were read from.
  const pages = [first, ...(later?.first === first ? later.pages : [])];
  const cursor = pages.at(-1)?.nextCursor;
  const more = (from: string) =>
    store.attempt(async () => {
      const next = await store.core.listSuggestionItems(JSON.parse(of) as SuggestionKind, from);
      setLater({ first, pages: [...pages.slice(1), next] });
    });
  return (
    <div className="change-items">
      <table className="list list-suggestion">
        <thead>
          <tr>
            <th scope="col">{folders ? "Folder" : "File"}</th>
            <th scope="col">In</th>
            <th scope="col" className="end">
              Size
            </th>
            <th scope="col" className="end">
              {folders ? "Last change" : "Modified"}
            </th>
            <th scope="col">
              <span className="hidden">Actions</span>
            </th>
          </tr>
        </thead>
        <tbody>
          {pages
            .flatMap(({ items }) => items)
            .map(({ id, name, displayFolder, bytes, modifiedMs }) => (
              <tr key={id}>
                <td className="cut" title={name}>
                  {name}
                </td>
                <td className="muted cut" title={displayFolder}>
                  {displayFolder}
                </td>
                <td className="end">{formatSize(bytes)}</td>
                <td className="end">{formatDate(modifiedMs, formats)}</td>
                <td className="end">
                  <Button
                    look="link"
                    aria-label={`Show ${name}`}
                    onClick={() =>
                      void store.attempt(() => (folders ? store.core.revealFolder(id) : store.core.revealFile(id)))
                    }
                  >
                    Show
                  </Button>
                </td>
              </tr>
            ))}
        </tbody>
      </table>
      {cursor && (
        <div className="buttons">
          <Button small onClick={() => void more(cursor)}>
            Show more
          </Button>
        </div>
      )}
    </div>
  );
}
