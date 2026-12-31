import { ArrowLeft, FileQuestionMark, TriangleAlert } from "lucide-react";
import { useEffect, useState, type FormEvent } from "react";
import { useApp, useFormats, useSetting } from "../../app/context";
import type { FormerPlace } from "../../bridge/types";
import { Button, Line, Message, Panel } from "../../shared/controls";
import { FileIcon } from "../../shared/file-types";
import { formatWhen, type Formats } from "../../shared/format";
import { useFileActions } from "../files/use-file-actions";

const HOW_SURE: Record<FormerPlace["files"][number]["howSure"], string> = {
  followed: "Now here.",
  sameFile: "Very likely this file, in another folder.",
  sameContents: "Same contents. It can also be a copy that was always there.",
  sameNameSizeAndDate: "Same name, size and date. Likely, but not proven.",
};

const former = (place: FormerPlace, formats: Formats) => {
  const seen = `noticed by a scan ${formatWhen(place.noticedMs, formats)}`;
  if (place.now === "moved") return `Moved or renamed, ${seen}. It was in `;
  if (place.now === "maybe") return `No longer there, ${seen}. It was in `;
  return `No longer listed, ${seen}. It may be deleted, skipped, or outside your folders. It was in `;
};

/** Where files were, from what earlier scans noticed. It brings nothing back. */
export function FormerPlaces({ text: first, onClose }: { text: string; onClose(): void }) {
  const { store, openSettings } = useApp();
  const formats = useFormats();
  const remember = useSetting("privacy.rememberMoved").value;
  const [text, setText] = useState(first);
  const [asked, setAsked] = useState(first);
  const [places, setPlaces] = useState<FormerPlace[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  useEffect(() => {
    if (asked === "") return undefined;
    let current = true;
    store.core.findFormerPlaces(asked).then(
      (found) => {
        if (!current) return;
        setPlaces(found);
        setProblem(null);
      },
      (error: unknown) => current && setProblem(store.explain(error).message),
    );
    return () => {
      current = false;
    };
  }, [store, asked]);
  const onSubmit = (event: FormEvent) => {
    event.preventDefault();
    setPlaces(null);
    setAsked(text.trim());
  };
  return (
    <div className="page">
      <div className="with-icon">
        <Button look="icon" icon={ArrowLeft} aria-label="Back to the files" onClick={onClose} />
        <h1>Where did my file go?</h1>
      </div>
      <p className="muted">Uses what Nearfold noticed during earlier scans. It cannot recover deleted files.</p>
      <form className="rule-form" onSubmit={onSubmit}>
        <input
          aria-label="Name, or part of a name"
          placeholder="Name, or part of a name"
          maxLength={200}
          value={text}
          onChange={(event) => setText(event.target.value)}
        />
        <Button look="main" type="submit" disabled={text.trim() === ""}>
          Look
        </Button>
      </form>
      {remember === "off" ? (
        <Panel>
          <Message icon={FileQuestionMark} title="Old places are not remembered" text="Switch on “Remember where files were” to use this from the next scan on.">
            <Button onClick={() => openSettings("privacy")}>Open Settings</Button>
          </Message>
        </Panel>
      ) : problem ? (
        <Panel>
          <Message icon={TriangleAlert} tone="warning" title="This could not be read" text={problem} />
        </Panel>
      ) : asked === "" ? null : places === null ? (
        <p className="muted">Looking…</p>
      ) : places.length === 0 ? (
        <Panel>
          <Message
            icon={FileQuestionMark}
            title="Nothing noticed about that name"
            text="No scan has seen a file with this name move, get a new name or go away. An ordinary search finds files that are still there."
          />
        </Panel>
      ) : (
        places.map((place) => (
          <Panel key={`${place.displayFolder}/${place.name}/${place.noticedMs}`}>
            <Line
              icon={FileQuestionMark}
              title={<span className="path">{place.name}</span>}
              detail={
                <>
                  {former(place, formats)}
                  <span className="path">{place.displayFolder}</span>
                </>
              }
            />
            {place.files.map((found) => (
              <Found key={found.file.id} found={found} />
            ))}
          </Panel>
        ))
      )}
    </div>
  );
}

function Found({ found: { file, howSure } }: { found: FormerPlace["files"][number] }) {
  const actions = useFileActions();
  return (
    <Line
      mark={<FileIcon extension={file.extension} />}
      title={<span className="path">{file.name}</span>}
      detail={
        <>
          {`${HOW_SURE[howSure]} `}
          <span className="path">{file.displayFolder}</span>
        </>
      }
    >
      <Button look="link" aria-label={`Show ${file.name} in its folder`} onClick={() => void actions.reveal(file)}>
        Show in folder
      </Button>
    </Line>
  );
}
