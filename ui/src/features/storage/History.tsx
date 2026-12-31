import { ChartLine, Folder } from "lucide-react";
import { useState } from "react";
import { useApp, useFormats } from "../../app/context";
import type { Core } from "../../bridge/core";
import type { StorageHistory } from "../../bridge/types";
import { Button, Line, Message, Panel } from "../../shared/controls";
import { formatCount, formatDate, formatMonth, formatSize, type Formats } from "../../shared/format";
import { Confirm } from "../dialogs/Confirm";
import { useAnswer } from "../use-answer";
import { Bars } from "./Bars";
import { Unreadable } from "./Storage";
import { CATEGORIES } from "./uses";

const askHistory = (core: Core) => core.getStorageHistory();

/** What the folders held after each scan. Nothing here is worked out or guessed. */
export function History() {
  const { store } = useApp();
  const formats = useFormats();
  const { answer, problem, retry } = useAnswer(askHistory);
  const [asking, setAsking] = useState(false);
  const remove = <Button onClick={() => setAsking(true)}>Delete history</Button>;
  return (
    <>
      {problem ? (
        <>
          <Unreadable problem={problem} onRetry={retry} />
          <div className="buttons">{remove}</div>
        </>
      ) : !answer ? (
        <p className="muted">Reading the history…</p>
      ) : answer.months.length === 0 ? (
        <Panel>
          <Message
            icon={ChartLine}
            title="Nothing measured yet"
            text="Nearfold notes how much space your folders use at the end of each scan."
          />
        </Panel>
      ) : (
        <>
          <div className="spread">
            <p className="muted">Measured at the end of each scan. Nothing is estimated.</p>
            {remove}
          </div>
          <Months history={answer} formats={formats} />
          <Folders history={answer} formats={formats} />
        </>
      )}
      {asking && (
        <Confirm
          title="Delete the storage history?"
          text="The measurements are deleted and can’t be brought back. Your files and the index stay. The next scan starts a new history."
          action="Delete history"
          run={async () => {
            await store.core.deleteStorageHistory();
            retry();
          }}
          onClose={() => setAsking(false)}
        />
      )}
    </>
  );
}

type PartProps = { history: StorageHistory; formats: Formats };

function Months({ history: { months }, formats }: PartProps) {
  const uses = months.toReversed().map(({ year, month, files, bytes }) => ({
    key: `${year}-${month}`,
    label: formatMonth(year, month, formats),
    files,
    bytes,
  }));
  const partial = months.filter(({ complete }) => !complete).map(({ year, month }) => formatMonth(year, month, formats));
  return (
    <Panel title="Space used by month">
      <Bars uses={uses} />
      {partial.length > 0 && (
        <p className="panel-text small muted buttons">
          {`Not every folder was scanned in ${partial.join(", ")}, so the total there leaves some out.`}
        </p>
      )}
    </Panel>
  );
}

const signed = (value: number, text: string) => (value === 0 ? text : `${value > 0 ? "+" : "−"}${text}`);
const signedSize = (bytes: number) => signed(bytes, formatSize(Math.abs(bytes)));

function Folders({ history: { folders }, formats }: PartProps) {
  return (
    <Panel title="Change in each folder, about the last 30 days">
      {folders.length === 0 && (
        <p className="panel-text buttons muted">This is shown when a folder has been scanned at least twice.</p>
      )}
      {folders.map(({ displayPath, fromMs, toMs, files, bytes, most }) => (
        <Line
          key={displayPath}
          icon={Folder}
          title={<span className="path">{displayPath}</span>}
          detail={[
            `${formatDate(fromMs, formats)} to ${formatDate(toMs, formats)}`,
            signed(files, formatCount(Math.abs(files), "file")),
            most && `${CATEGORIES[most[0]]} changed the most: ${signedSize(most[1])}`,
          ]
            .filter(Boolean)
            .join(". ")}
        >
          <strong>{signedSize(bytes)}</strong>
        </Line>
      ))}
    </Panel>
  );
}
