import { Plus, X } from "lucide-react";
import { useEffect, useState, type FormEvent } from "react";
import { toAppError } from "../../bridge/core";
import type { Exclusion, ExclusionKind } from "../../bridge/types";
import { useApp } from "../../app/context";
import { Button, Select } from "../../shared/controls";

const KINDS = [
  ["dir_name", "Folder name"],
  ["extension", "File type"],
] as const;

const show = (rule: Exclusion) => (rule.kind === "extension" ? `*.${rule.pattern}` : rule.pattern);

/** The skip rules for one folder, or for every folder when `rootId` is null. Changes are saved at once. */
export function SkipRules({ rootId }: { rootId: number | null }) {
  const { store } = useApp();
  const [rules, setRules] = useState<readonly Exclusion[] | null>(null);
  const [kind, setKind] = useState<ExclusionKind>("dir_name");
  const [pattern, setPattern] = useState("");
  const [problem, setProblem] = useState<string | null>(null);

  useEffect(() => {
    let current = true;
    store.core.listExclusions().then(
      (all) => current && setRules(all),
      (error: unknown) => current && setProblem(toAppError(error).message),
    );
    return () => {
      current = false;
    };
  }, [store]);

  const run = async (action: () => Promise<unknown>) => {
    setProblem(null);
    try {
      await action();
      setRules(await store.core.listExclusions());
    } catch (error) {
      setProblem(toAppError(error).message);
    }
  };

  const add = (event: FormEvent) => {
    event.preventDefault();
    // People write a file type as ".tmp" or "*.tmp".
    const text = kind === "extension" ? pattern.trim().replace(/^\*?\./, "") : pattern.trim();
    void run(async () => {
      await store.core.addExclusion(rootId, kind, text);
      setPattern("");
    });
  };

  const mine = rules?.filter((rule) => rule.rootId === rootId);
  return (
    <>
      <p className="muted">
        {rootId === null
          ? "Skipped in every folder. Changes take effect at the next scan."
          : "Skipped only in this folder, as well as what Settings skips everywhere. Changes take effect at the next scan."}
      </p>
      <ul className="rules">
        {mine?.map((rule) => (
          <li key={rule.id}>
            <span className="path">{show(rule)}</span>
            <Button
              look="icon"
              icon={X}
              aria-label={`Stop skipping ${show(rule)}`}
              onClick={() => void run(() => store.core.removeExclusion(rule.id))}
            />
          </li>
        ))}
        {mine?.length === 0 && <li className="rules-none muted">Nothing extra is skipped.</li>}
      </ul>
      <form className="rule-form" onSubmit={add}>
        <Select
          label="What to skip"
          value={kind}
          choices={KINDS}
          onChange={(value) => setKind(value === "extension" ? "extension" : "dir_name")}
        />
        <input
          aria-label={kind === "extension" ? "File type" : "Folder name"}
          placeholder={kind === "extension" ? ".tmp" : "Old backups"}
          value={pattern}
          onChange={(event) => setPattern(event.target.value)}
        />
        <Button icon={Plus} type="submit" disabled={pattern.trim() === ""}>
          Add
        </Button>
      </form>
      <p className="problem" role="alert">
        {problem}
      </p>
    </>
  );
}
