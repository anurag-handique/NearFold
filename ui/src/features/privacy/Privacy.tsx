import { FileDown, TriangleAlert } from "lucide-react";
import { useEffect, useState } from "react";
import { toAppError } from "../../bridge/core";
import type { PrivacyStatus } from "../../bridge/types";
import { Vault } from "./Vault";
import { useApp, useAppState, useSetting } from "../../app/context";
import { Button, Line, Message, Panel, Status } from "../../shared/controls";
import { formatCount, formatSize } from "../../shared/format";
import { PRODUCT_NAME } from "../../shared/product";

export function Privacy() {
  const { store, openSettings, openStorage, showDialog } = useApp();
  const { roots, revision, texts, meaning, ai } = useAppState();
  const skipSystem = useSetting("scan.skipSystem").value === "on";
  const remembers = useSetting("privacy.rememberOpened").value === "on";
  const searches = useSetting("search.history").value === "on";
  const questions = useSetting("assistant.history").value;
  const asks = useSetting("privacy.updateCheck").value === "on";
  const [status, setStatus] = useState<PrivacyStatus | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [tries, setTries] = useState(0);

  useEffect(() => {
    let current = true;
    store.core.getPrivacyStatus().then(
      (answer) => {
        if (!current) return;
        setStatus(answer);
        setProblem(null);
      },
      (error: unknown) => current && setProblem(toAppError(error).message),
    );
    return () => {
      current = false;
    };
    // oxlint-disable-next-line react/exhaustive-effect-dependencies -- the facts change with the index, and `tries` retries
  }, [store, revision, tries]);

  const editFolders = (
    <Button look="link" onClick={() => openSettings("folders")}>
      Edit
    </Button>
  );
  const usual = skipSystem ? "Skipped" : "Not skipped";

  return (
    <div className="page">
      <div>
        <h1>Privacy</h1>
        <p className="muted">What {PRODUCT_NAME} reads, what it keeps, and what can use the network.</p>
      </div>
      {problem && (
        <Panel>
          <Message icon={TriangleAlert} tone="warning" title="The privacy facts could not be read" text={problem}>
            <Button onClick={() => setTries(tries + 1)}>Try again</Button>
          </Message>
        </Panel>
      )}
      <Vault />
      <div className="columns">
        {status && (
          <>
            <Panel title="Network">
              <Line
                title={`${PRODUCT_NAME} features that use the network`}
                detail="No account and no tracking"
              />
              {status.networkFeatures.map((name) => (
                <Line key={name} title={name} />
              ))}
              <Line title="Update check">{asks ? "At each start" : "Only when you press Check now"}</Line>
              {ai && <Line title="Model download">Only when you press Download</Line>}
              {ai && (
                <Line
                  title="AI models"
                  detail="They run on this PC in a separate process that is blocked from the internet and from your files"
                />
              )}
              <Line
                title="Web component that shows this window"
                detail="WebView2 on Windows, WebKitGTK on Linux. It made no requests in our last test, but a system update could change that."
              />
            </Panel>
            <Panel title="Stored on this PC">
              <Line
                title="Index of names, sizes and dates"
                detail={<span className="path">{`${status.indexPath}, ${formatSize(status.indexBytes)}`}</span>}
              />
              {texts && (
                <Line
                  title="Text of documents"
                  detail={
                    texts.read > 0
                      ? `The index also holds the text of ${formatCount(texts.read, "document")}`
                      : "None is stored"
                  }
                />
              )}
              {meaning && meaning.ready > 0 && (
                <Line
                  title="Search by meaning"
                  detail={`Numbers that describe what ${formatCount(meaning.ready, "document")} are about. They stay in the index too.`}
                />
              )}
              <Line
                title="Files you opened from Neofile"
                detail={remembers ? "Which ones, when last and how often. They stay in the index and you can clear them." : "Not remembered"}
              >
                <Button look="link" aria-label="Edit what recent files remember" onClick={() => openSettings("privacy")}>
                  Edit
                </Button>
              </Line>
              {searches && <Line title="What you searched for" detail="The last 20 searches. They stay in the index and you can forget them under the search box." />}
              {ai && questions !== "off" && (
                <Line title="Questions and answers" detail={`For ${questions} days, in questions.json beside the index`}>
                  <Button look="link" aria-label="Edit how long questions are kept" onClick={() => openSettings("ai", "assistant.history")}>
                    Edit
                  </Button>
                </Line>
              )}
              <Line title="Your profile" detail="Your name, your date of birth if you gave it, and your picture, in profile.json beside the index">
                <Button look="link" aria-label="Edit your profile" onClick={() => openSettings("profile")}>
                  Edit
                </Button>
              </Line>
              <Line
                title="Storage history"
                detail="How much space your folders used after each scan, in history.db beside the index"
              >
                <Button look="link" aria-label="Show the storage history" onClick={() => openStorage("history")}>
                  Show
                </Button>
              </Line>
              <Line title="Log" detail={<span className="path">{status.logPath}</span>} />
              <Line
                title="Encryption"
                detail={
                  status.encrypted
                    ? "The index can’t be read without the key"
                    : "People with access to your user account can read the index"
                }
              >
                <strong>{status.encrypted ? "On" : "Off"}</strong>
              </Line>
            </Panel>
          </>
        )}
        <Panel title={`Folders ${PRODUCT_NAME} can read`} action={editFolders}>
          {roots.length === 0 && <Line title="None" />}
          {roots.map((root) => (
            <Line key={root.id} title={<span className="path">{root.displayPath}</span>}>
              {root.status === "unavailable" && <Status tone="warning">Unavailable</Status>}
            </Line>
          ))}
        </Panel>
        <Panel title="What is left out" action={editFolders}>
          <Line title="System and program folders">{usual}</Line>
          <Line title="Browser data and caches">{usual}</Line>
          <Line title="Links to other folders">Never followed</Line>
          <Line title="Files stored only in the cloud" detail="Listed by name">
            Never downloaded
          </Line>
        </Panel>
      </div>
      <div className="spread">
        <p className="muted">Deleting the index does not touch your files. You can scan again at any time.</p>
        <div className="buttons">
          <Button icon={FileDown} onClick={() => showDialog({ name: "exportData" })}>
            Export data
          </Button>
          <Button look="danger" onClick={() => showDialog({ name: "deleteIndex" })}>
            Delete index
          </Button>
        </div>
      </div>
    </div>
  );
}
