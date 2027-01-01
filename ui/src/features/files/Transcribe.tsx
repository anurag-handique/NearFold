import { AudioLines, TriangleAlert } from "lucide-react";
import { useState } from "react";
import { useApp, useAppState, useSetting } from "../../app/context";
import type { FileRow } from "../../bridge/types";
import { Button, Message, Progress, Segments } from "../../shared/controls";
import { Dialog } from "../../shared/Dialog";
import { formatSeconds } from "../../shared/format";

const LANGUAGES = { en: "English", hi: "Hindi" } as const;

/** Starts a transcript, or shows how far it is. Only versions that come with voice have it. */
export function TranscribeButton({ file }: { file: FileRow }) {
  const { store, showDialog } = useApp();
  const { voice, transcribing } = useAppState();
  if (!voice) return null;
  const now = transcribing?.now?.fileId === file.id ? transcribing.now : null;
  const waits = transcribing?.waiting.some((one) => one.fileId === file.id);
  if (!now && !waits) {
    return (
      <Button icon={AudioLines} onClick={() => showDialog({ name: "transcribe", file })}>
        Transcribe…
      </Button>
    );
  }
  const done = now ? formatSeconds(now.doneMs / 1000) : "";
  const total = now?.totalMs ? ` of ${formatSeconds(now.totalMs / 1000)}` : "";
  return (
    <div className="transcribing">
      <span className="small muted">{now ? `Transcribing, ${done}${total}` : "Waits to be transcribed"}</span>
      <Button small aria-label={`Stop transcribing ${file.name}`} onClick={() => void store.cancelTranscript(file.id)}>
        Stop
      </Button>
      {now && (
        <Progress label={`Transcribing ${file.name}`} paused={false} share={now.totalMs ? now.doneMs / now.totalMs : undefined} />
      )}
    </div>
  );
}

export function Transcribe({ file, onClose }: { file: FileRow; onClose(): void }) {
  const { store, openSettings } = useApp();
  const { voice } = useAppState();
  const here = (["en", "hi"] as const).filter((language) => voice?.models.some((model) => model.here && model.language === language));
  const usual = useSetting("voice.language").value;
  const [chosen, setChosen] = useState<"en" | "hi" | undefined>(here.find((language) => language === usual) ?? here[0]);
  const [problem, setProblem] = useState<string | null>(null);
  if (!chosen) {
    return (
      <Dialog title={`Transcribe ${file.name}`} onClose={onClose}>
        <p>Nearfold needs a speech model for this. You choose one and download it in Settings.</p>
        <div className="dialog-footer">
          <Button onClick={onClose}>Close</Button>
          <Button
            look="main"
            onClick={() => {
              onClose();
              openSettings("voice");
            }}
          >
            Choose a speech model
          </Button>
        </div>
      </Dialog>
    );
  }
  const start = async () => {
    try {
      await store.transcribe(file.id, chosen);
      onClose();
    } catch (error) {
      setProblem(store.explain(error).message);
    }
  };
  return (
    <Dialog title={`Transcribe ${file.name}`} onClose={onClose}>
      <p>
        Writes down what is said, with the times, so that you can search for it. It works on this PC, and the file is
        only read. A long recording takes many minutes; you can go on working.
      </p>
      <Segments
        label="Language that is spoken"
        value={chosen}
        choices={here.map((language) => [language, LANGUAGES[language]] as const)}
        onChange={(language) => setChosen(language as "en" | "hi")}
      />
      {here.length < 2 && <p className="small muted">The model for the other language is in Settings, under Voice.</p>}
      {problem && <Message icon={TriangleAlert} tone="warning" title="It could not be started" text={problem} />}
      <div className="dialog-footer">
        <Button onClick={onClose}>Cancel</Button>
        <Button look="main" onClick={() => void start()}>
          Transcribe
        </Button>
      </div>
    </Dialog>
  );
}
