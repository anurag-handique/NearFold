import { useEffect, useState } from "react";
import { useApp } from "../../app/context";
import type { AiOutcome, FileRow, MovePlan } from "../../bridge/types";
import { Button } from "../../shared/controls";
import { Dialog } from "../../shared/Dialog";
import { onlyLetters } from "../../shared/tags";
import { moveReason } from "../organise/words";
import { useWork } from "./use-work";
import { Working } from "./Working";

type Suggestion = Extract<AiOutcome, { kind: "suggestion" }>;

const SURE = {
  low: "Little of this was found in the text. Look closely.",
  medium: "Some of this was found in the text.",
  high: "All of this was found in the text.",
} as const;

export function Suggest({ file, onClose }: { file: FileRow; onClose(): void }) {
  const { work, problem, start } = useWork();
  useEffect(() => void start({ kind: "suggest", fileId: file.id }), [start, file.id]);
  const found = work?.result?.kind === "suggestion" ? work.result : null;
  return (
    <Dialog title="Suggested name and tags" onClose={onClose}>
      <p className="path muted">{file.name}</p>
      <Working work={work} problem={problem} onStop={onClose} />
      {found ? (
        <Found found={found} onClose={onClose} />
      ) : (
        <div className="dialog-footer">
          <Button onClick={onClose}>Cancel</Button>
        </div>
      )}
    </Dialog>
  );
}

/** Tags are chosen here. A new name is planned first, and the plan is what the person approves. */
function Found({ found, onClose }: { found: Suggestion; onClose(): void }) {
  const { store } = useApp();
  const sure = found.confidence !== "low";
  // Only what the person could type as well.
  const offered = found.tags.filter((tag) => onlyLetters(tag) === tag);
  const [tags, setTags] = useState<ReadonlySet<string>>(() => new Set(sure ? offered : []));
  const [name, setName] = useState(found.name ?? "");
  const [rename, setRename] = useState(sure && found.name !== null);
  const [plan, setPlan] = useState<MovePlan | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const wanted = rename && name.trim() !== "" && name.trim() !== found.file.name;
  const item = plan?.items[0];

  const run = async (action: () => Promise<void>) => {
    setBusy(true);
    setProblem(null);
    try {
      await action();
    } catch (error) {
      setProblem(store.explain(error).message);
    }
    setBusy(false);
  };
  const keepTags = async () => {
    if (tags.size === 0) return;
    // Read again, so that nothing the file got meanwhile is lost.
    const [details, all] = await Promise.all([store.core.getFile(found.file.id), store.core.listGroups()]);
    const known = all.filter((group) => group.kind === "tag" && tags.has(group.name.toLowerCase()));
    const names = new Set(known.map((group) => group.name.toLowerCase()));
    const ids = new Set([...details.groups, ...known].map((group) => group.id));
    await store.core.setFileGroups(
      found.file.id,
      [...ids],
      [...tags].filter((tag) => !names.has(tag)),
      details.note ?? "",
    );
    store.libraryChanged();
  };
  const next = () =>
    run(async () => {
      if (wanted) {
        setPlan(await store.core.planRename(found.file.id, name.trim()));
        return;
      }
      await keepTags();
      onClose();
    });
  const approve = () =>
    run(async () => {
      if (!plan || !item) return;
      await keepTags();
      store.follow(await store.core.approveMoves(plan.id, [item.number]));
      onClose();
    });

  if (plan) {
    return (
      <>
        {item ? (
          <>
            <p className="path">{`${item.name} → ${item.newName}`}</p>
            {item.problem && <p className="warning">{moveReason(item.problem)}</p>}
            {item.renamed && <p className="warning">The name is taken there, so it would get this one.</p>}
            <p className="small muted">Nothing has changed yet. You can undo this from Activity.</p>
          </>
        ) : (
          <p>The file has this name already.</p>
        )}
        <p className="problem" role="alert">
          {problem}
        </p>
        <div className="dialog-footer">
          <Button onClick={() => setPlan(null)}>Back</Button>
          <Button look="main" busy={busy} disabled={busy || !item || item.problem !== null} onClick={() => void approve()}>
            {tags.size > 0 ? "Rename and add tags" : "Rename"}
          </Button>
        </div>
      </>
    );
  }
  return (
    <>
      <div className="fields rule-fields">
        {found.name !== null && (
          <>
            <label className="rule-check">
              <input type="checkbox" checked={rename} onChange={(event) => setRename(event.target.checked)} />
              Give the file a new name
            </label>
            <input aria-label="New name" maxLength={200} disabled={!rename} value={name} onChange={(event) => setName(event.target.value)} />
          </>
        )}
        {offered.map((tag) => (
          <label key={tag} className="rule-check">
            <input
              type="checkbox"
              checked={tags.has(tag)}
              onChange={() => {
                const chosen = new Set(tags);
                if (!chosen.delete(tag)) chosen.add(tag);
                setTags(chosen);
              }}
            />
            {`Tag: ${tag}`}
          </label>
        ))}
      </div>
      {found.name === null && offered.length === 0 && <p>There is no good suggestion for this file.</p>}
      <p>{found.reason}</p>
      <p className="small muted">{`${SURE[found.confidence]} Suggested by a model on this PC. It can be wrong.`}</p>
      <p className="problem" role="alert">
        {problem}
      </p>
      <div className="dialog-footer">
        <Button onClick={onClose}>Cancel</Button>
        <Button look="main" busy={busy} disabled={busy || (!wanted && tags.size === 0)} onClick={() => void next()}>
          {wanted ? "Check the new name" : "Add tags"}
        </Button>
      </div>
    </>
  );
}
