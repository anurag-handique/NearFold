import { CircleCheck, HardDrive, TriangleAlert, Unplug } from "lucide-react";
import { useApp, useFormats } from "../../app/context";
import type { ScanJob } from "../../bridge/types";
import { Button, Line, Message, Panel } from "../../shared/controls";
import { capitalise, formatSize, formatWhen } from "../../shared/format";
import type { Alert } from "./find-alerts";

/** What needs the person, each with the one thing that helps. */
export function Alerts({ alerts }: { alerts: readonly Alert[] }) {
  const { store, openSettings, showDialog } = useApp();
  const formats = useFormats();
  if (alerts.length === 0) {
    return (
      <Panel>
        <Message icon={CircleCheck} title="Nothing needs your attention" text="Folders that can’t be reached and work that stopped early are listed here." />
      </Panel>
    );
  }
  const when = (job: ScanJob) =>
    `${capitalise(formatWhen(job.startedMs, formats))}. ${job.state === "failed" ? "It ended with a problem." : "Neofile closed before it ended."}`;
  return (
    <Panel>
      {alerts.map((alert) => {
        if (alert.kind === "index") {
          return (
            <Line
              key="index"
              icon={HardDrive}
              title={`The index takes ${formatSize(alert.size.bytes)}`}
              detail="More than the size you chose in Settings. Remove a folder, or switch off search inside documents, to make it smaller."
            >
              <Button small onClick={() => openSettings("performance", "performance.indexLimit")}>
                Open setting
              </Button>
            </Line>
          );
        }
        if (alert.kind === "away") {
          const { id, displayPath } = alert.root;
          return (
            <Line
              key={`root ${id}`}
              icon={Unplug}
              title={<span className="path">{`${displayPath} can’t be reached`}</span>}
              detail="Its drive may not be connected. Its index is kept."
            >
              <Button small aria-label={`Manage ${displayPath}`} onClick={() => showDialog({ name: "manage", rootId: id })}>
                Manage
              </Button>
              <Button small aria-label={`Check ${displayPath} again`} onClick={() => void store.scan([id])}>
                Check again
              </Button>
            </Line>
          );
        }
        if (alert.kind === "scan") {
          const { id, displayPath } = alert.root;
          return (
            <Line
              key={`root ${id}`}
              icon={TriangleAlert}
              title={<span className="path">{`The last scan of ${displayPath} did not finish`}</span>}
              detail={when(alert.job)}
            >
              <Button small aria-label={`Scan ${displayPath} again`} onClick={() => void store.scan([id])}>
                Scan again
              </Button>
            </Line>
          );
        }
        const { title, again, run } = {
          copies: {
            title: "The last check for copies did not finish",
            again: "Check for copies again",
            run: () => store.findCopies(),
          },
          texts: {
            title: "Reading documents did not finish",
            again: "Read documents again",
            run: () => store.readDocuments(),
          },
          meaning: {
            title: "Preparing search by meaning did not finish",
            again: "Prepare again",
            run: () => store.prepareMeaning(),
          },
        }[alert.kind];
        return (
          <Line
            key={alert.kind}
            icon={TriangleAlert}
            title={title}
            detail={`${when(alert.job)} Starting it again goes on from there.`}
          >
            <Button small onClick={() => void run()}>
              {again}
            </Button>
          </Line>
        );
      })}
    </Panel>
  );
}
