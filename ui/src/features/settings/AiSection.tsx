import { Download } from "lucide-react";
import { useApp, useAppState, useSetting } from "../../app/context";
import type { AiModel } from "../../bridge/types";
import { Button, Line, Panel, Progress, Status, Switch } from "../../shared/controls";
import { formatCount, formatNumber, formatSize } from "../../shared/format";
import { SETTINGS } from "../../shared/settings";
import { Preferences } from "./Preferences";
import { STAGES } from "../downloads/running";
import { SettingLine } from "./Group";

/** Everything here is off until the person switches it on and gets a model file. */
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
              setting="search.meaning"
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
                <Line title="A model for search is missing" detail="Download one below" />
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
            detail="Answers come from your documents, with the places they are from."
            control="switch"
          />
          {asking.value === "on" && (
            <>
              {answers.length === 0 && <Line title="A model for answers is missing" detail="Download one below" />}
              {answers.length > 1 && <SettingLine setting="assistant.model" control="select" />}
              <SettingLine setting="assistant.style" control="segments" />
              <SettingLine setting="assistant.sources" detail="Fewer is faster, and misses more" control="segments" />
              <SettingLine setting="assistant.history" detail="On this PC, beside the index and not encrypted like it. Deleting the index deletes them." control="select" />
              <SettingLine setting="assistant.unload" detail="A model takes gigabytes. The first question after that waits while it opens." control="select" />
              <Preferences />
              <SettingLine
                setting="assistant.suggestChanges"
                detail="From the text of a document. Nothing is renamed or moved before you approve it."
                control="segments"
              />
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

const GROUPS = [
  ["answers", "For answers"],
  ["search", "For search by meaning"],
] as const;

function Models({ models }: { models: readonly AiModel[] }) {
  const { store, showDialog } = useApp();
  const { ai } = useAppState();
  const choose = () =>
    void store.attempt(async () => {
      const chosen = await store.core.chooseModel();
      if (chosen) showDialog({ name: "addModel", chosen });
    });
  return (
    <section className="group">
      <div className="spread">
        <h2>Models</h2>
        <Button look="link" onClick={choose}>
          Add a file you already have…
        </Button>
      </div>
      {ai && ai.problems.length > 0 && (
        <Panel>
          {ai.problems.map(({ id, name, text }) => (
            <Line key={id} title={<Status tone="warning">{`${name} was not added`}</Status>} detail={text} />
          ))}
        </Panel>
      )}
      {GROUPS.map(([purpose, title]) => (
        <Panel key={purpose} title={title}>
          {models
            .filter((model) => model.purpose === purpose)
            .map((model) => (
              <Model key={model.id} model={model} />
            ))}
        </Panel>
      ))}
      <p className="small muted">
        Neofile uses the network only when you press Download here. Every file is compared with the tested one before
        use, and any other file is refused, because a model file can be made to do harm.
      </p>
    </section>
  );
}

function Model({ model }: { model: AiModel }) {
  const { store, showDialog } = useApp();
  const { ai } = useAppState();
  const now = ai?.adding.find(({ id }) => id === model.id);
  const stopped = !model.here && model.partial > 0;
  const about = `${formatSize(model.size)} · ${model.licence} · ${model.maker}`;
  let detail = about;
  if (now) detail = now.stage === "waiting" ? STAGES.waiting : `${STAGES[now.stage]}, ${formatSize(now.done)} of ${formatSize(now.total)}`;
  else if (stopped) detail = `${about} · ${formatSize(model.partial)} downloaded`;
  else if (!model.here && !model.site) detail = `${about} · add the file yourself: ${model.file}`;
  return (
    <>
      <Line title={model.name} detail={detail}>
        {now ? (
          <Button small aria-label={`Stop ${model.name}`} onClick={() => void store.cancelAddingModel(model.id)}>
            {now.stage === "downloading" ? "Pause" : "Cancel"}
          </Button>
        ) : model.broken ? (
          <Status tone="warning">Damaged</Status>
        ) : model.here ? (
          <Status tone="good">Added</Status>
        ) : null}
        {!now && !model.here && model.site && (
          <Button
            small
            look="main"
            icon={Download}
            aria-label={`${stopped ? "Resume" : "Download"} ${model.name}`}
            onClick={() => showDialog({ name: "downloadModel", model })}
          >
            {stopped ? "Resume" : "Download"}
          </Button>
        )}
        {!now && !model.here && !model.site && !model.broken && <span className="muted">Not added</span>}
        {!now && stopped && (
          <Button
            small
            aria-label={`Discard the download of ${model.name}`}
            onClick={() => void store.discardDownload(model.id)}
          >
            Discard
          </Button>
        )}
        {!now && (model.here || model.broken) && (
          <Button small aria-label={`Remove ${model.name}`} onClick={() => showDialog({ name: "removeModel", model })}>
            Remove…
          </Button>
        )}
      </Line>
      {now && <Progress label={`${STAGES[now.stage]} ${model.name}`} paused={now.stage === "waiting"} share={now.done / now.total} />}
    </>
  );
}
