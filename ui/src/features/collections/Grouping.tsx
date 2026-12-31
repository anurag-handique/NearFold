import { Plus, X } from "lucide-react";
import { useEffect, useState, type FormEvent } from "react";
import { useApp } from "../../app/context";
import type { FileGroup, FileRow } from "../../bridge/types";
import { Button } from "../../shared/controls";
import { Dialog } from "../../shared/Dialog";

const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();

/** The tags, collections and note of one file. Nothing is kept until Save. */
export function Grouping({ file, onClose }: { file: FileRow; onClose(): void }) {
  const { store } = useApp();
  const [all, setAll] = useState<FileGroup[] | null>(null);
  const [chosen, setChosen] = useState<ReadonlySet<number>>(new Set());
  const [added, setAdded] = useState<readonly string[]>([]);
  const [tag, setTag] = useState("");
  const [note, setNote] = useState("");
  const [problem, setProblem] = useState<string | null>(null);

  useEffect(() => {
    let current = true;
    Promise.all([store.core.listGroups(), store.core.getFile(file.id)]).then(
      ([groups, details]) => {
        if (!current) return;
        setAll(groups);
        setChosen(new Set(details.groups.map(({ id }) => id)));
        setNote(details.note ?? "");
      },
      (error: unknown) => current && setProblem(store.explain(error).message),
    );
    return () => {
      current = false;
    };
  }, [store, file.id]);

  const tags = (all ?? []).filter(({ kind }) => kind === "tag");
  const collections = (all ?? []).filter(({ kind }) => kind === "collection");
  const choose = (id: number, on: boolean) => {
    const next = new Set(chosen);
    if (on) next.add(id);
    else next.delete(id);
    setChosen(next);
  };
  /** Takes what is typed as well, so that Save never loses a tag that was not added yet. */
  const withTyped = () => {
    const name = tag.trim();
    const known = tags.find((each) => same(each.name, name));
    if (name === "" || added.some((each) => same(each, name))) return { chosen, added };
    return known ? { chosen: new Set([...chosen, known.id]), added } : { chosen, added: [...added, name] };
  };
  const addTag = (event: FormEvent) => {
    event.preventDefault();
    const next = withTyped();
    setChosen(next.chosen);
    setAdded(next.added);
    setTag("");
  };
  const save = () => {
    const next = withTyped();
    store.core.setFileGroups(file.id, [...next.chosen], [...next.added], note).then(
      () => {
        store.libraryChanged();
        onClose();
      },
      (error: unknown) => setProblem(store.explain(error).message),
    );
  };

  return (
    <Dialog title="Tags, collections and note" onClose={onClose}>
      <p className="path muted">{file.name}</p>
      <div className="grouping">
        <h3 className="small muted">Tags</h3>
        <form className="chips" onSubmit={addTag}>
          {tags
            .filter(({ id }) => chosen.has(id))
            .map(({ id, name }) => (
              <Chip key={id} name={name} onRemove={() => choose(id, false)} />
            ))}
          {added.map((name) => (
            <Chip key={name} name={name} onRemove={() => setAdded(added.filter((each) => each !== name))} />
          ))}
          <input
            aria-label="New tag"
            placeholder="Add a tag"
            list="known-tags"
            maxLength={80}
            value={tag}
            onChange={(event) => setTag(event.target.value)}
          />
          <datalist id="known-tags">
            {tags
              .filter(({ id }) => !chosen.has(id))
              .map(({ id, name }) => (
                <option key={id}>{name}</option>
              ))}
          </datalist>
          <Button small type="submit" icon={Plus} disabled={tag.trim() === ""}>
            Add tag
          </Button>
        </form>
        <h3 className="small muted">Collections</h3>
        {all && collections.length === 0 ? (
          <p className="small muted">There are none yet. Make one on the Collections screen.</p>
        ) : (
          <div className="checks">
            {collections.map(({ id, name }) => (
              <label key={id}>
                <input type="checkbox" checked={chosen.has(id)} onChange={(event) => choose(id, event.target.checked)} />
                <span>{name}</span>
              </label>
            ))}
          </div>
        )}
        <label className="note-field">
          <span className="small muted">Note</span>
          <textarea
            rows={4}
            maxLength={10_000}
            disabled={!all}
            value={note}
            onChange={(event) => setNote(event.target.value)}
          />
        </label>
      </div>
      <p className="small muted">Search finds the file by the words of its note. Stored on this PC. The file itself is not changed.</p>
      <p className="problem" role="alert">
        {problem}
      </p>
      <div className="dialog-footer">
        <Button onClick={onClose}>Cancel</Button>
        <Button look="main" disabled={!all} onClick={save}>
          Save
        </Button>
      </div>
    </Dialog>
  );
}

function Chip({ name, onRemove }: { name: string; onRemove(): void }) {
  return (
    <span className="chip">
      <span className="cut">{name}</span>
      <Button look="icon" small icon={X} aria-label={`Take off ${name}`} onClick={onRemove} />
    </span>
  );
}
