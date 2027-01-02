import { useCallback, useEffect, useState } from "react";
import { useApp, useFormats } from "../../app/context";
import { toAppError, type Core } from "../../bridge/core";
import type { ImportPreview } from "../../bridge/types";
import { Button, Line, Panel } from "../../shared/controls";
import { Dialog } from "../../shared/Dialog";
import { formatDateTime } from "../../shared/format";
import { useAnswer } from "../use-answer";

/** The settings as text. What was changed in it is shown before anything is done. */
export function SettingsText({ onClose }: { onClose(): void }) {
  const { store, showDialog } = useApp();
  const [text, setText] = useState<string | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  useEffect(() => {
    let current = true;
    store.core.getSettingsText().then(
      (found) => current && setText(found),
      (error: unknown) => current && setProblem(store.explain(error).message),
    );
    return () => {
      current = false;
    };
  }, [store]);
  const check = async () => {
    try {
      const preview = await store.core.readSettingsText(text ?? "");
      showDialog({ name: "importSettings", preview, from: "text" });
    } catch (error) {
      setProblem(toAppError(error).message);
    }
  };
  return (
    <Dialog wide title="Edit settings as text" onClose={onClose}>
      <p className="muted">Your folders, searches and questions are not in it. A setting you delete here stays as it is.</p>
      <textarea
        className="settings-text"
        aria-label="Settings as text"
        rows={18}
        spellCheck={false}
        value={text ?? ""}
        disabled={text === null}
        onChange={(event) => {
          setText(event.target.value);
          setProblem(null);
        }}
      />
      <p className="problem" role="alert">
        {problem}
      </p>
      <div className="dialog-footer">
        <Button onClick={onClose}>Cancel</Button>
        <Button look="main" disabled={text === null} onClick={() => void check()}>
          Show changes…
        </Button>
      </div>
    </Dialog>
  );
}

/** The copies on this PC, to go back to. */
export function SettingsBackups({ onClose }: { onClose(): void }) {
  const { store, showDialog } = useApp();
  const formats = useFormats();
  const ask = useCallback((core: Core) => core.listSettingsBackups(), []);
  const { answer, problem, retry } = useAnswer(ask);
  const show = (preview: ImportPreview) => showDialog({ name: "importSettings", preview, from: "copy" });
  return (
    <Dialog title="Copies of the settings" onClose={onClose}>
      <p className="muted">They are on this PC, beside the index. Deleting the index deletes them.</p>
      {problem && <p className="problem">{problem}</p>}
      {answer && (
        <Panel>
          {answer.length === 0 && <Line title="No copies yet" />}
          {answer.map(({ atMs }) => {
            const when = formatDateTime(atMs, formats);
            return (
              <Line key={atMs} title={when}>
                <Button small aria-label={`Go back to ${when}`} onClick={() => void store.attempt(async () => show(await store.core.readSettingsBackup(atMs)))}>
                  Go back…
                </Button>
              </Line>
            );
          })}
        </Panel>
      )}
      <div className="dialog-footer">
        <Button
          onClick={() =>
            void store.attempt(async () => {
              const made = await store.core.backUpSettings();
              store.notify("info", made ? "A copy of the settings was made." : "Nothing has changed since the last copy.");
              retry();
            })
          }
        >
          Make a copy now
        </Button>
        <Button look="main" onClick={onClose}>
          Done
        </Button>
      </div>
    </Dialog>
  );
}
