import { Download } from "lucide-react";
import { useApp, useAppState, useSetting } from "../../app/context";
import type { VoiceModel } from "../../bridge/voice";
import { Button, Line, Panel, Progress, Status } from "../../shared/controls";
import { formatSize } from "../../shared/format";
import { SettingLine } from "./Settings";

/** Everything here is off until the person switches it on and downloads a model. */
export function VoiceSection() {
  const { voice } = useAppState();
  const on = useSetting("voice.on").value === "on";
  const language = useSetting("voice.language").value;
  if (!voice) return null;
  const ready = voice.models.some((model) => model.here && model.language === language);
  return (
    <>
      <section className="group">
        <h2>Voice</h2>
        <Panel>
          <SettingLine
            setting="voice.on"
            detail="Say what you would type. Nearfold listens only while you hold the key, and shows it."
            control="switch"
          />
          {on && (
            <>
              <SettingLine setting="voice.language" control="segments" />
              {ready ? (
                <Line title="Hold to talk" detail="Or press Talk at the bottom of the window">
                  <span className="keys">
                    <kbd>Ctrl</kbd>
                    <kbd>Space</kbd>
                  </span>
                </Line>
              ) : (
                <Line title="A model for this language is missing" detail="Download it below" />
              )}
              <SettingLine
                setting="voice.read"
                detail="Reads answers to spoken questions, with a voice from below or else with one of your system"
                control="switch"
              />
            </>
          )}
        </Panel>
        <p className="small muted">
          The sound stays on this PC and is not kept. Nearfold uses the microphone and speaker that your system uses.
          Nothing is renamed or moved by voice alone: you still see and approve each change.
        </p>
      </section>
      <section className="group">
        <h2>Speech models</h2>
        {voice.problems.length > 0 && (
          <Panel>
            {voice.problems.map(({ id, name, text }) => (
              <Line key={id} title={<Status tone="warning">{`${name} was not added`}</Status>} detail={text} />
            ))}
          </Panel>
        )}
        <Panel>
          {voice.models.map((model) => (
            <Model key={model.id} model={model} />
          ))}
        </Panel>
      </section>
      <section className="group">
        <h2>Voices for reading aloud</h2>
        <Panel>
          {voice.voices.map((model) => (
            <Model key={model.id} model={model} />
          ))}
        </Panel>
        <p className="small muted">
          These sound more natural than the voices of your system and work without the internet. The language follows the
          text that is read. Without a voice for it, one of your system is used.
        </p>
      </section>
    </>
  );
}

const LANGUAGES = { en: "English", hi: "Hindi" } as const;

function Model({ model }: { model: VoiceModel }) {
  const { store, showDialog } = useApp();
  const { voice } = useAppState();
  const now = voice?.adding.find(({ id }) => id === model.id);
  const stopped = !model.here && model.partial > 0;
  let detail = `${LANGUAGES[model.language]} · ${formatSize(model.size)} · ${model.licence} · ${model.maker}`;
  if (now) detail = `Downloading, ${formatSize(now.done)} of ${formatSize(now.total)}`;
  else if (stopped) detail = `${detail} · ${formatSize(model.partial)} downloaded`;
  return (
    <>
      <Line title={model.name} detail={detail}>
        {now && (
          <Button small aria-label={`Pause ${model.name}`} onClick={() => void store.cancelVoiceDownload(model.id)}>
            Pause
          </Button>
        )}
        {!now && model.here && <Status tone="good">Added</Status>}
        {!now && !model.here && (
          <Button
            small
            look="main"
            icon={Download}
            aria-label={`${stopped ? "Resume" : "Download"} ${model.name}`}
            onClick={() => showDialog({ name: "downloadVoice", model })}
          >
            {stopped ? "Resume" : "Download"}
          </Button>
        )}
        {!now && (model.here || stopped) && (
          <Button small aria-label={`Remove ${model.name}`} onClick={() => showDialog({ name: "removeVoice", model })}>
            Remove…
          </Button>
        )}
      </Line>
      {now && <Progress label={`Downloading ${model.name}`} paused={false} share={now.done / now.total} />}
    </>
  );
}
