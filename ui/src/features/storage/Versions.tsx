import { FileSearch, FileText } from "lucide-react";
import { useCallback, useState } from "react";
import { useApp, useAppState, useFormats, useSetting } from "../../app/context";
import type { Core } from "../../bridge/core";
import type { VersionGroup, VersionMember, VersionNote } from "../../bridge/documents";
import type { Page } from "../../bridge/types";
import { Button, Message, Panel } from "../../shared/controls";
import { FileIcon } from "../../shared/file-types";
import { formatCount, formatDate } from "../../shared/format";
import { useAnswer } from "../use-answer";
import type { Pair } from "./Compare";
import { Unreadable } from "./Storage";

function reason(member: VersionMember, names: Map<number, string>): string {
  const other = names.get(member.with) ?? "another one here";
  if (member.byPerson) return `You joined it with ${other}`;
  const text = member.sameText ? "Same text as" : `About ${member.percent ?? 0}% of the wording of`;
  return `${text} ${other}${member.sameTitle ? ", same title" : ""}`;
}

function noted(note: VersionNote, names: Map<number, string>): string {
  const name = (id: number) => names.get(id) ?? "one file";
  switch (note.kind) {
    case "numberAndDate":
      return `${name(note.highest)} has the highest number, but ${name(note.newest)} was changed later.`;
    case "changedAfterFinal":
      return `${name(note.newer)} was changed after ${name(note.last)}, which is named as final or signed.`;
    default:
      return "More than one is named as final.";
  }
}

/** Likely versions of one document. It never says which one is right. */
export function Versions({ onCompare }: { onCompare(pair: Pair): void }) {
  const { store } = useApp();
  const { texts } = useAppState();
  const on = useSetting("search.contents").value === "on";
  // Asked again after the person decided something.
  const [round, setRound] = useState(0);
  const ask = useCallback((core: Core) => (round >= 0 ? core.listVersions() : core.listVersions("0")), [round]);
  const { answer, problem, retry } = useAnswer(ask);
  const [removed, setRemoved] = useState<{
    file: number;
    name: string;
    others: number[];
  } | null>(null);
  if (!texts || !on) {
    return (
      <Panel>
        <Message
          icon={FileText}
          title="Find versions of documents"
          text="Neofile has to read your documents first. A copy of the text is kept in the index on this PC."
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
  const set = (file: number, name: string, others: number[], apart: boolean) =>
    store.attempt(async () => {
      await store.core.setVersionsApart(file, others, apart);
      setRemoved(apart ? { file, name, others } : null);
      setRound((value) => value + 1);
    });
  return (
    <>
      <p className="muted">Likely versions, by their names and text. The newest is not always the right one.</p>
      {removed && (
        <p>
          {`${removed.name} is kept out of that group. `}
          <Button look="link" onClick={() => void set(removed.file, removed.name, removed.others, false)}>
            Undo
          </Button>
        </p>
      )}
      {answer.items.length === 0 ? (
        <Panel>
          <Message
            icon={FileSearch}
            title="No versions found"
            text="Only documents with at least 30 words of text are compared."
          />
        </Panel>
      ) : (
        <Groups key={`${round} ${answer.items.length}`} first={answer} onCompare={onCompare} onApart={set} />
      )}
    </>
  );
}

type GroupProps = {
  onCompare(pair: Pair): void;
  onApart(file: number, name: string, others: number[], apart: boolean): void;
};

function Groups({ first, ...actions }: GroupProps & { first: Page<VersionGroup> }) {
  const { store } = useApp();
  const [later, setLater] = useState<Page<VersionGroup> | null>(null);
  const items = later ? [...first.items, ...later.items] : first.items;
  const cursor = (later ?? first).nextCursor;
  const more = (from: string) =>
    store.attempt(async () => {
      const page = await store.core.listVersions(from);
      setLater({ ...page, items: [...(later?.items ?? []), ...page.items] });
    });
  return (
    <>
      {items.map((group) => (
        <Group key={group.members[0]?.file.id} group={group} {...actions} />
      ))}
      {cursor && (
        <div className="buttons">
          <Button onClick={() => void more(cursor)}>Show more</Button>
        </div>
      )}
    </>
  );
}

function Group({ group, onCompare, onApart }: GroupProps & { group: VersionGroup }) {
  const formats = useFormats();
  const names = new Map(group.members.map(({ file }) => [file.id, file.name]));
  return (
    <Panel title={`Versions of ${group.members[0]?.file.name ?? "a document"}`}>
      {group.notes.map((note) => (
        <p key={note.kind} className="panel-text">
          {noted(note, names)}
        </p>
      ))}
      <table className="list list-similar list-versions">
        <thead>
          <tr>
            <th scope="col">File</th>
            <th scope="col">Name says</th>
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
          {group.members.map((member) => (
            <tr key={member.file.id}>
              <td>
                <span className="cell-name" title={member.file.displayFolder}>
                  <FileIcon extension={member.file.extension} />
                  <span className="cut">{member.file.name}</span>
                </span>
              </td>
              <td>{member.marks.join(", ")}</td>
              <td className="end">{formatDate(member.file.modifiedMs, formats)}</td>
              <td className="muted">{reason(member, names)}</td>
              <td className="end">
                <Button
                  look="link"
                  aria-label={`Compare ${member.file.name}`}
                  onClick={() => onCompare({ left: member.with, right: member.file.id })}
                >
                  Compare
                </Button>{" "}
                <Button
                  look="link"
                  aria-label={`${member.file.name} is not a version`}
                  onClick={() =>
                    onApart(
                      member.file.id,
                      member.file.name,
                      [...names.keys()].filter((id) => id !== member.file.id),
                      true,
                    )
                  }
                >
                  Not a version
                </Button>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      {group.more > 0 && <p className="panel-text small muted">{`And ${formatCount(group.more, "more file")}.`}</p>}
    </Panel>
  );
}
