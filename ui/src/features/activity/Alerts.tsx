import { CircleCheck, TriangleAlert, Unplug } from "lucide-react";
import { useApp, useFormats } from "../../app/context";
import type { ScanJob } from "../../bridge/types";
import { Button, Line, Message, Panel } from "../../shared/controls";
import { capitalise, formatWhen } from "../../shared/format";
import type { Alert } from "./find-alerts";

/** What needs the person, each with the one thing that helps. */
export function Alerts({ alerts }: { alerts: readonly Alert[] }) {
  const { store, showDialog } = useApp();
  const formats = useFormats();
  if (alerts.length === 0) {
    return (
      <Panel>
        <Message icon={CircleCheck} title="Nothing needs your attention" text="Folders that can’t be reached and work that stopped early are listed here." />
      </Panel>
    );
  }
  const when = (job: ScanJob) =>
    `${capitalise(formatWhen(job.startedMs, formats))}. ${job.state === "failed" ? "It ended with a problem." : "Nearfold closed before it ended."}`;
  return (
    <Panel>
      {alerts.map((alert) => {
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
        const copies = alert.kind === "copies";
        return (
          <Line
            key={alert.kind}
            icon={TriangleAlert}
            title={copies ? "The last check for copies did not finish" : "Reading documents did not finish"}
            detail={`${when(alert.job)} Starting it again goes on from there.`}
          >
            <Button small onClick={() => void (copies ? store.findCopies() : store.readDocuments())}>
              {copies ? "Check for copies again" : "Read documents again"}
            </Button>
          </Line>
        );
      })}
    </Panel>
  );
}
