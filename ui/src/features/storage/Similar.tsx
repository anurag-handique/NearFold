import { FileSearch, FileText } from "lucide-react";
import { useState } from "react";
import { useApp, useAppState, useFormats, useSetting } from "../../app/context";
import { isOpen } from "../../app/store";
import type { Core } from "../../bridge/core";
import type { Page, SimilarFile, SimilarGroup } from "../../bridge/types";
import { Button, Message, Panel } from "../../shared/controls";
import { FileIcon } from "../../shared/file-types";
import { formatCount, formatDate, formatSize } from "../../shared/format";
import { useAnswer } from "../use-answer";
import type { Pair } from "./Compare";
import { Unreadable } from "./Storage";

const askSimilar = (core: Core) => core.listSimilar();

function reason({ percent, sameText, sameName }: SimilarFile): string {
  const text = sameText ? "Same text" : `About ${percent}% of the wording in common`;
  return sameName ? `${text}, similar name` : text;
}

/** Documents with much of their wording in common. An estimate, so they are only called likely. */
export function Similar({ onCompare }: { onCompare(pair: Pair): void }) {
  const { store } = useApp();
  const { texts, jobs } = useAppState();
  const on = useSetting("search.contents").value === "on";
  const { answer, problem, retry } = useAnswer(askSimilar);
  const reading = jobs.some((job) => job.kind === "texts" && isOpen(job));
  if (!texts || !on) {
    return (
      <Panel>
        <Message
          icon={FileText}
          title="Find similar documents"
          text={
            texts
              ? "Neofile compares the text of your documents. It has to read them first. A copy of the text is kept in the index on this PC."
              : "This version can’t read the text of documents, so it can’t compare them."
          }
        >
          {texts && (
            <Button look="main" onClick={() => void store.setContents(true)}>
              Read my documents
            </Button>
          )}
        </Message>
      </Panel>
    );
  }
  if (problem) return <Unreadable problem={problem} onRetry={retry} />;
  if (!answer) return <p className="muted">Comparing documents…</p>;
  const unfinished = reading ? " Documents are still being read, so there may be more." : "";
  if (answer.items.length === 0) {
    return (
      <Panel>
        <Message
          icon={FileSearch}
          title="No similar documents found"
          text={`Only documents with at least 30 words of text are compared.${unfinished}`}
        />
      </Panel>
    );
  }
  return (
    <>
      <p className="muted">
        {`Likely related documents, by their text. Check before relying on them: the newest is not always the right one.${unfinished}`}
      </p>
      {/* A changed list starts at its first page again. */}
      <Groups
        key={JSON.stringify(answer.items.map(({ file, others }) => [file.id, others.length]))}
        first={answer}
        onCompare={onCompare}
      />
    </>
  );
}

type GroupsProps = { first: Page<SimilarGroup>; onCompare(pair: Pair): void };

function Groups({ first, onCompare }: GroupsProps) {
  const { store } = useApp();
  const [later, setLater] = useState<Page<SimilarGroup> | null>(null);
  const items = later ? [...first.items, ...later.items] : first.items;
  const cursor = (later ?? first).nextCursor;
  const more = (from: string) =>
    store.attempt(async () => {
      const page = await store.core.listSimilar(from);
      setLater({ ...page, items: [...(later?.items ?? []), ...page.items] });
    });
  return (
    <>
      {items.map((group) => (
        <Group key={group.file.id} group={group} onCompare={onCompare} />
      ))}
      {cursor && (
        <div className="buttons">
          <Button onClick={() => void more(cursor)}>Show more</Button>
        </div>
      )}
    </>
  );
}

function Group({ group, onCompare }: { group: SimilarGroup; onCompare(pair: Pair): void }) {
  const formats = useFormats();
  const rows = [{ file: group.file, why: "The oldest of these", other: false }].concat(
    group.others.map((other) => ({
      file: other.file,
      why: reason(other),
      other: true,
    })),
  );
  return (
    <Panel title={`Likely related to ${group.file.name}`}>
      <table className="list list-similar">
        <thead>
          <tr>
            <th scope="col">File</th>
            <th scope="col" className="end">
              Size
            </th>
            <th scope="col" className="end">
              Modified
            </th>
            <th scope="col">Why grouped</th>
            <th scope="col">
              <span className="hidden">Actions</span>
            </th>
          </tr>
        </thead>
        <tbody>
          {rows.map(({ file, why, other }) => (
            <tr key={file.id}>
              <td>
                <span className="cell-name" title={file.displayFolder}>
                  <FileIcon extension={file.extension} />
                  <span className="cut">{file.name}</span>
                </span>
              </td>
              <td className="end">{formatSize(file.size)}</td>
              <td className="end">{formatDate(file.modifiedMs, formats)}</td>
              <td className="muted">{why}</td>
              <td className="end">
                {other && (
                  <Button
                    look="link"
                    aria-label={`Compare ${group.file.name} with ${file.name}`}
                    onClick={() => onCompare({ left: group.file.id, right: file.id })}
                  >
                    Compare
                  </Button>
                )}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      {group.more > 0 && <p className="panel-text small muted">{`And ${formatCount(group.more, "more file")}.`}</p>}
    </Panel>
  );
}
