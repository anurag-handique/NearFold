import { Plus } from "lucide-react";
import { useApp, useAppState, useSetting } from "../../app/context";
import type { AiModel } from "../../bridge/types";
import { Button, Line, Panel, Progress, Status, Switch } from "../../shared/controls";
import { formatCount, formatNumber, formatSize } from "../../shared/format";
import { SETTINGS } from "../../shared/settings";
import { SettingLine } from "./Settings";

/** Everything here is off until the person switches it on and adds a model file. */
export function AiSection() {
  const { store, go } = useApp();
  const { ai, meaning } = useAppState();
  const contents = useSetting("search.contents").value === "on";
  const byMeaning = useSetting("search.meaning").value;
  const asking = useSetting("assistant.on");
  if (!ai) return null;
  const answers = ai.models.filter((model) => model.purpose === "answers" && model.here);
  const { title } = SETTINGS["search.meaning"];
  return (
    <>
      {meaning && (
        <section className="group">
          <h2>Search</h2>
          <Panel>
            <Line
              title={title}
              detail={
                contents
                  ? "Finds documents about something, even in other words. Preparing them can take hours the first time."
                  : "Needs Search inside documents, which is off"
              }
            >
              <Switch label={title} value={byMeaning} onChange={(next) => void store.setMeaning(next === "on")} />
            </Line>
            {meaning.on &&
              (meaning.model ? (
                <Line
                  title={`${formatNumber(meaning.ready)} of ${formatCount(meaning.documents, "document")} ready`}
                  detail={meaning.ready < meaning.documents ? "This goes on in the background. See Activity." : undefined}
                />
              ) : (
                <Line title="A model for search is missing" detail="Add one below" />
              ))}
          </Panel>
          <p className="small muted">Switching it off removes what was prepared from the index at once.</p>
        </section>
      )}
      <section className="group">
        <h2>Questions</h2>
        <Panel>
          <SettingLine
            setting="assistant.on"
            detail="Answers come from your documents, with the places they are from. Questions and answers are not kept."
            control="switch"
          />
          {asking.value === "on" && (
            <>
              {answers.length === 0 && <Line title="A model for answers is missing" detail="Add one below" />}
              {answers.length > 1 && <SettingLine setting="assistant.model" control="select" />}
              <SettingLine setting="assistant.style" control="segments" />
              {answers.length > 0 && (
                <Line title="Ready">
                  <Button look="link" onClick={() => go("ask")}>
                    Ask a question
                  </Button>
                </Line>
              )}
            </>
          )}
        </Panel>
      </section>
      <Models models={ai.models} />
    </>
  );
}

function Models({ models }: { models: readonly AiModel[] }) {
  const { store, showDialog } = useApp();
  const { ai } = useAppState();
  const choose = () =>
    void store.attempt(async () => {
      const chosen = await store.core.chooseModel();
      if (chosen) showDialog({ name: "addModel", chosen });
    });
  const adding = ai?.adding;
  return (
    <section className="group">
      <div className="spread">
        <h2>Model files</h2>
        <Button small icon={Plus} disabled={Boolean(adding)} onClick={choose}>
          Add a model file…
        </Button>
      </div>
      <Panel>
        {adding && (
          <>
            <Line
              title={`${adding.checking ? "Checking" : "Copying"} ${adding.name}`}
              detail={`${formatSize(adding.done)} of ${formatSize(adding.total)}`}
            >
              <Button small onClick={() => void store.cancelAddingModel()}>
                Cancel
              </Button>
            </Line>
            <Progress label={`Adding ${adding.name}`} paused={false} share={adding.done / adding.total} />
          </>
        )}
        {ai?.problem && (
          <Line title={<Status tone="warning">The model was not added</Status>} detail={ai.problem} />
        )}
        {models.map((model) => (
          <Line
            key={model.id}
            title={model.name}
            detail={
              <>
                {`For ${model.purpose === "search" ? "search by meaning" : "answers"}. ${formatSize(model.size)}, ${model.licence}, ${model.maker}. File: `}
                <span className="path">{model.file}</span>
              </>
            }
          >
            {model.broken ? (
              <Status tone="warning">Damaged</Status>
            ) : model.here ? (
              <Status tone="good">Added</Status>
            ) : (
              <span className="muted">Not added</span>
            )}
            {(model.here || model.broken) && (
              <Button
                small
                aria-label={`Remove ${model.name}`}
                onClick={() => showDialog({ name: "removeModel", model })}
              >
                Remove…
              </Button>
            )}
          </Line>
        ))}
      </Panel>
      <p className="small muted">
        Nearfold never downloads a model. Get one of these files yourself, then add it here. Any other file is refused,
        because a model file can be made to do harm.
      </p>
    </section>
  );
}
