import { Plus, TriangleAlert } from "lucide-react";
import { useApp, useSetting } from "../../app/context";
import type { Core } from "../../bridge/core";
import { Button, Line, Message, Panel, Switch } from "../../shared/controls";
import { SETTINGS } from "../../shared/settings";
import { useAnswer } from "../use-answer";

const askFolders = (core: Core) => core.listPrivateFolders();

/** What recent files may remember and show. */
export function RecentPrivacy() {
  const { store } = useApp();
  const remember = useSetting("privacy.rememberOpened");
  const { answer, problem, retry } = useAnswer(askFolders);
  const change = (action: () => Promise<unknown>) => void store.attempt(action).then(retry);
  if (!remember.supported) return null;
  const { title } = SETTINGS["privacy.rememberOpened"];
  return (
    <section className="group">
      <div className="spread">
        <h2>Recent files</h2>
        <Button small icon={Plus} onClick={() => change(() => store.core.addPrivateFolder())}>
          Add private folder
        </Button>
      </div>
      <Panel>
        <Line title={title} detail="Only files opened from Nearfold. Switching this off also clears the list.">
          <Button
            small
            aria-label="Clear the list of opened files"
            disabled={remember.value === "off"}
            onClick={() =>
              void store.attempt(async () => {
                await store.core.forgetOpenedFiles();
                store.notify("info", "The list of opened files was cleared.");
              })
            }
          >
            Clear
          </Button>
          <Switch label={title} value={remember.value} onChange={remember.set} />
        </Line>
        {problem ? (
          <Message icon={TriangleAlert} tone="warning" title="The private folders could not be read" text={problem}>
            <Button onClick={retry}>Try again</Button>
          </Message>
        ) : (
          answer?.map((folder) => (
            <Line key={folder.id} title={<span className="path">{folder.displayPath}</span>} detail="Private folder">
              <Button
                small
                aria-label={`Remove ${folder.displayPath} from private folders`}
                onClick={() => change(() => store.core.removePrivateFolder(folder.id))}
              >
                Remove
              </Button>
            </Line>
          ))
        )}
      </Panel>
      <p className="small muted">Recent files leaves private folders out. Search still finds what is in them.</p>
    </section>
  );
}
