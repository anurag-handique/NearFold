import { useCallback, useEffect, useState, type FormEvent } from "react";
import { useApp } from "../../app/context";
import type { FileRule, RuleAction, RuleChoices, RuleFolder, RulePreview } from "../../bridge/types";
import { Button, Progress, Select } from "../../shared/controls";
import { Dialog } from "../../shared/Dialog";
import { formatCount } from "../../shared/format";
import { MB } from "../files/query";
import { useAssistant, useWork } from "../ask/use-work";
import { Working } from "../ask/Working";
import { moveReason } from "./words";

/** Tries a rule on the files that are there now. Leaving the screen stops it. */
export function usePreview() {
  const { store } = useApp();
  const [preview, setPreview] = useState<RulePreview | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => () => void store.core.cancelRulePreview().catch(() => undefined), [store]);
  const show = useCallback(
    async (choices: RuleChoices) => {
      setBusy(true);
      setProblem(null);
      setPreview(null);
      try {
        setPreview(await store.core.previewRule(choices));
      } catch (error) {
        setProblem(store.explain(error).message);
      }
      setBusy(false);
    },
    [store],
  );
  return { preview, problem, busy, show, clear: () => setPreview(null) };
}

export function Matches({ preview }: { preview: RulePreview }) {
  const { files, matches, unknown } = preview;
  return (
    <div aria-live="polite">
      <p>
        {preview.cancelled ? "Stopped before the end. " : ""}
        {`${formatCount(matches, "existing file")} would match.`}
        {unknown > 0 && ` ${formatCount(unknown, "file")} could not be judged, because the text has not been read.`}
      </p>
      {files.length > 0 && (
        <div className="rule-matches">
          <table className="skipped plan">
            <thead>
              <tr>
                <th scope="col">File</th>
                <th scope="col">Suggestion</th>
              </tr>
            </thead>
            <tbody>
              {files.map((file) => (
                <tr key={file.fileId}>
                  <td className="path">{`${file.name} in ${file.displayFolder}`}</td>
                  <td className={file.problem ? "warning" : "path"}>
                    {file.problem ? moveReason(file.problem) : ([file.newFolder, file.newName].filter(Boolean).join(": ") || "Tell me")}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
          {matches > files.length && <p className="small muted">{`Only the first ${formatCount(files.length, "file")} are listed.`}</p>}
        </div>
      )}
    </div>
  );
}

const ACTIONS = [
  ["move", "Suggest a folder"],
  ["rename", "Suggest a new name"],
  ["tell", "Only tell me"],
] as const;

const WHEN = [
  ["new", "A file is new"],
  ["changed", "A file is new or changed"],
] as const;

const list = (text: string) =>
  text
    .split(",")
    .map((word) => word.trim())
    .filter(Boolean);

/** Undefined when it is not a size. */
function size(text: string): number | null | undefined {
  if (text.trim() === "") return null;
  const value = Number(text.trim().replace(",", "."));
  return Number.isFinite(value) && value >= 0 ? Math.round(value * MB) : undefined;
}

const shown = (bytes: number | null | undefined) => (bytes === null || bytes === undefined ? "" : String(Number((bytes / MB).toFixed(6))));

/** What the form shows for a rule, or for a new one. */
const fieldsOf = (before: RuleChoices | undefined) => ({
  name: before?.name ?? "",
  folder: String(before?.folder ?? 0),
  below: before?.below ?? false,
  when: before?.changed ? "changed" : "new",
  types: before?.types.join(", ") ?? "",
  nameWords: before?.nameWords.join(", ") ?? "",
  textWords: before?.textWords.join(", ") ?? "",
  larger: shown(before?.largerThan),
  smaller: shown(before?.smallerThan),
  action: before?.action.kind ?? "move",
  to: before?.action.kind === "move" ? before.action.to : "",
  newName: before?.action.kind === "rename" ? before.action.name : "{year}-{month} {name}",
});

export function RuleForm({ rule, onClose }: { rule: FileRule | null; onClose(): void }) {
  const { store } = useApp();
  const before = rule?.choices;
  const [folders, setFolders] = useState<RuleFolder[]>([]);
  const { helps } = useAssistant();
  const [doubts, setDoubts] = useState<readonly string[]>([]);
  const [fields, setFields] = useState(() => fieldsOf(before));
  const { preview, problem, busy, show, clear } = usePreview();
  const [wrong, setWrong] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  useEffect(() => {
    let current = true;
    store.core.listRuleFolders().then(
      (all) => {
        if (!current) return;
        setFolders(all);
        setFields((now) => (now.folder === "0" && !rule && all[0] ? { ...now, folder: String(all[0].id) } : now));
      },
      (error: unknown) => current && setWrong(store.explain(error).message),
    );
    return () => {
      current = false;
    };
  }, [store, rule]);

  const set = (change: Partial<typeof fields>) => {
    setFields({ ...fields, ...change });
    setWrong(null);
    clear();
  };
  const read = (): RuleChoices | null => {
    const [largerThan, smallerThan] = [size(fields.larger), size(fields.smaller)];
    if (largerThan === undefined || smallerThan === undefined) {
      setWrong("Enter sizes as numbers of MB, such as 2.5.");
      return null;
    }
    const action: RuleAction =
      fields.action === "move" ? { kind: "move", to: fields.to } : fields.action === "rename" ? { kind: "rename", name: fields.newName } : { kind: "tell" };
    return {
      name: fields.name,
      folder: Number(fields.folder),
      below: fields.below,
      changed: fields.when === "changed",
      types: list(fields.types),
      nameWords: list(fields.nameWords),
      textWords: list(fields.textWords),
      largerThan,
      smallerThan,
      action,
    };
  };
  const onSubmit = async (event: FormEvent) => {
    event.preventDefault();
    const choices = read();
    if (!choices) return;
    setSaving(true);
    try {
      await store.core.saveRule(rule?.id ?? null, choices);
      onClose();
    } catch (error) {
      setWrong(store.explain(error).message);
      setSaving(false);
    }
  };
  const choices: [string, string][] = folders.map((folder) => [String(folder.id), folder.displayPath]);
  if (!choices.some(([id]) => id === fields.folder)) choices.unshift([fields.folder, "Choose a folder"]);

  return (
    <Dialog wide title={rule ? `Edit ${rule.choices.name}` : "New rule"} onClose={onClose}>
      {helps && !rule && (
        <InWords
          onRule={(written, found) => {
            setFields(fieldsOf(written));
            setDoubts(found);
            clear();
          }}
        />
      )}
      {doubts.length > 0 && (
        <ul className="band">
          {doubts.map((doubt) => (
            <li key={doubt}>{doubt}</li>
          ))}
        </ul>
      )}
      <form onSubmit={(event) => void onSubmit(event)}>
        <div className="fields rule-fields">
          <label>
            Name
            <input maxLength={100} value={fields.name} onChange={(event) => set({ name: event.target.value })} />
          </label>
          <div className="rule-pair">
            <Select label="When" value={fields.when} choices={WHEN} onChange={(when) => set({ when })} />
            <Select label="In this folder" value={fields.folder} choices={choices} onChange={(folder) => set({ folder })} />
          </div>
          <label className="rule-check">
            <input type="checkbox" checked={fields.below} onChange={(event) => set({ below: event.target.checked })} />
            Also in the folders inside it
          </label>
          <p className="small muted">All of these must be true. Leave a field empty if it does not matter. Put a comma between words.</p>
          <div className="rule-pair">
            <label>
              File types
              <input placeholder="pdf, docx" value={fields.types} onChange={(event) => set({ types: event.target.value })} />
            </label>
            <label>
              Name has one of
              <input placeholder="invoice, bill" value={fields.nameWords} onChange={(event) => set({ nameWords: event.target.value })} />
            </label>
          </div>
          <label>
            Text has one of
            <input value={fields.textWords} onChange={(event) => set({ textWords: event.target.value })} />
          </label>
          <div className="rule-pair">
            <label>
              Larger than, in MB
              <input inputMode="decimal" value={fields.larger} onChange={(event) => set({ larger: event.target.value })} />
            </label>
            <label>
              Smaller than, in MB
              <input inputMode="decimal" value={fields.smaller} onChange={(event) => set({ smaller: event.target.value })} />
            </label>
          </div>
          <Select label="Then" value={fields.action} choices={ACTIONS} onChange={(action) => set({ action: action as RuleAction["kind"] })} />
          {fields.action === "move" && (
            <label>
              Folder, inside the approved folder. It can hold {"{year}"} and {"{month}"}
              <input placeholder="Invoices/{year}" value={fields.to} onChange={(event) => set({ to: event.target.value })} />
            </label>
          )}
          {fields.action === "rename" && (
            <label>
              New name, without the type. {"{name}"} is the name it has now
              <input value={fields.newName} onChange={(event) => set({ newName: event.target.value })} />
            </label>
          )}
        </div>
        {busy && <Progress label="Looking for matches" paused={false} />}
        {preview && <Matches preview={preview} />}
        <p className="problem" role="alert">
          {wrong ?? problem}
        </p>
        <div className="dialog-footer">
          <Button onClick={onClose}>Cancel</Button>
          <Button
            disabled={busy}
            onClick={() => {
              const now = read();
              if (now) void show(now);
            }}
          >
            Preview matches
          </Button>
          <Button look="main" type="submit" disabled={saving}>
            Save, turned off
          </Button>
        </div>
      </form>
    </Dialog>
  );
}

/** The model fills in the form and nothing else. The person checks, previews and saves it. */
function InWords({ onRule }: { onRule(choices: RuleChoices, doubts: string[]): void }) {
  const [text, setText] = useState("");
  const { work, problem, busy, start, drop } = useWork();
  const [used, setUsed] = useState(0);
  const result = work?.result;
  if (work && result?.kind === "rule" && used !== work.id) {
    setUsed(work.id);
    onRule(result.rule.choices, result.rule.doubts);
  }
  return (
    <div className="rule-words">
      <div className="rule-form">
        <input
          aria-label="The rule in your own words"
          placeholder="In your own words, such as: put new PDF invoices in Invoices"
          maxLength={1000}
          value={text}
          onChange={(event) => setText(event.target.value)}
        />
        <Button disabled={busy || text.trim() === ""} onClick={() => void start({ kind: "rule", text })}>
          Fill in the form
        </Button>
      </div>
      <Working work={work} problem={problem} onStop={drop} />
      {result?.kind === "rule" && <p className="small muted">Filled in by a model on this PC. Check every field: it can be wrong.</p>}
    </div>
  );
}
