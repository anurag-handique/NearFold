import { X } from "lucide-react";
import { useEffect, useId, useState, type FormEvent } from "react";
import { useApp } from "../../app/context";
import type { FileGroup, FileRow } from "../../bridge/types";
import { Button } from "../../shared/controls";
import { Dialog } from "../../shared/Dialog";
import { FileIcon } from "../../shared/file-types";
import { formatCount } from "../../shared/format";
import { MAX_TAG, TAG_RULE, onlyLetters } from "../../shared/tags";

/** What is written from now on. The index takes more, and what is longer already stays whole. */
const MAX_NOTE = 2000;

const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();

/** The tags, collections and note of one file. Nothing is kept until Save. */
export function Grouping({ file, onClose }: { file: FileRow; onClose(): void }) {
  const { store } = useApp();
  const [all, setAll] = useState<FileGroup[] | null>(null);
  const [chosen, setChosen] = useState<ReadonlySet<number>>(new Set());
  const [added, setAdded] = useState<readonly string[]>([]);
  const [tag, setTag] = useState("");
  /** What is wrong with the tag that is typed. */
  const [refused, setRefused] = useState<string | null>(null);
  const [note, setNote] = useState("");
  const [longest, setLongest] = useState(MAX_NOTE);
  const ids = useId();
  const [problem, setProblem] = useState<string | null>(null);

  useEffect(() => {
    let current = true;
    Promise.all([store.core.listGroups(), store.core.getFile(file.id)]).then(
      ([groups, details]) => {
        if (!current) return;
        setAll(groups);
        setChosen(new Set(details.groups.map(({ id }) => id)));
        setNote(details.note ?? "");
        setLongest(Math.max(MAX_NOTE, details.note?.trim().length ?? 0));
      },
      (error: unknown) => current && setProblem(store.explain(error).message),
    );
    return () => {
      current = false;
    };
  }, [store, file.id]);

  const tags = (all ?? []).filter(({ kind }) => kind === "tag");
  const collections = (all ?? []).filter(({ kind }) => kind === "collection");
  const longestTag = Math.max(MAX_TAG, ...tags.map(({ name }) => name.length));
  // More can be typed or pasted than fits, so that nothing is cut off unseen. It can't be saved until it is shorter.
  const tagOver = tag.trim().length - longestTag;
  const noteOver = note.trim().length - longest;
  const fits = tagOver <= 0 && noteOver <= 0;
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
    const name = tag.trim();
    if (name === "" || tagOver > 0) return;
    const there = [...tags.filter(({ id }) => chosen.has(id)).map((each) => each.name), ...added].find((each) => same(each, name));
    if (there) {
      setRefused(`This file already has the tag “${there}”.`);
      return;
    }
    const next = withTyped();
    setChosen(next.chosen);
    setAdded(next.added);
    setTag("");
  };
  const save = () => {
    if (!fits) return;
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
      <p className="grouping-file muted">
        <FileIcon extension={file.extension} />
        <span className="path">{file.name}</span>
      </p>
      <div className="grouping">
        <form onSubmit={addTag}>
          <div className="field-head">
            <label htmlFor={`${ids}tag`}>Tags</label>
            <Counter id={`${ids}tag-count`} length={tag.trim().length} max={longestTag} />
          </div>
          <div className="tag-box" data-problem={refused !== null || tagOver > 0 || undefined}>
            {tags
              .filter(({ id }) => chosen.has(id))
              .map(({ id, name }) => (
                <Chip key={id} name={name} onRemove={() => choose(id, false)} />
              ))}
            {added.map((name) => (
              <Chip key={name} name={name} onRemove={() => setAdded(added.filter((each) => each !== name))} />
            ))}
            <input
              id={`${ids}tag`}
              placeholder="Type a tag and press Enter"
              list={`${ids}known`}
              autoComplete="off"
              aria-invalid={refused !== null || tagOver > 0}
              aria-describedby={`${ids}tag-count`}
              value={tag}
              onChange={(event) => {
                const typed = event.target.value;
                // A tag from the list is taken as it is.
                const kept = tags.some(({ name }) => name === typed) ? typed : onlyLetters(typed);
                setTag(kept);
                setRefused(kept === typed ? null : TAG_RULE);
              }}
            />
            <datalist id={`${ids}known`}>
              {tags
                .filter(({ id }) => !chosen.has(id))
                .map(({ id, name }) => (
                  <option key={id}>{name}</option>
                ))}
            </datalist>
            {tag.trim() !== "" && tagOver <= 0 && (
              <Button look="link" type="submit">
                Add
              </Button>
            )}
          </div>
          <p className="problem small" role="alert">
            {tagOver > 0 ? tooLong("tag", tagOver) : refused}
          </p>
        </form>
        <fieldset>
          <legend className="field-head">Collections</legend>
          {all && collections.length === 0 ? (
            <p className="small muted">You have no collections yet. You can make one on the Collections screen.</p>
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
        </fieldset>
        <div>
          <div className="field-head">
            <label htmlFor={`${ids}note`}>Note</label>
            <Counter id={`${ids}note-count`} length={note.trim().length} max={longest} />
          </div>
          <textarea
            id={`${ids}note`}
            rows={5}
            placeholder="Anything you want to remember about this file"
            aria-invalid={noteOver > 0}
            aria-describedby={`${ids}note-count`}
            disabled={!all}
            value={note}
            onChange={(event) => setNote(event.target.value)}
          />
          <p className="problem small" role="alert">
            {noteOver > 0 && tooLong("note", noteOver)}
          </p>
          <p className="small muted">You can search for the words in your note. It stays on this PC, and the file is not changed.</p>
        </div>
      </div>
      <p className="problem" role="alert">
        {problem}
      </p>
      <div className="dialog-footer">
        <Button onClick={onClose}>Cancel</Button>
        <Button look="main" disabled={!all || !fits} onClick={save}>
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

const numbers = new Intl.NumberFormat("en-GB");

const tooLong = (what: string, over: number) => `This ${what} is too long. Remove ${formatCount(over, "character")} to save.`;

/** How much of a field is used. */
function Counter({ id, length, max }: { id: string; length: number; max: number }) {
  return (
    <span id={id} className={length > max ? "small field-full" : "small muted"}>
      {`${numbers.format(length)} / ${numbers.format(max)}`}
    </span>
  );
}
