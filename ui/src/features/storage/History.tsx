import { ChartLine, Folder } from "lucide-react";
import { useState } from "react";
import { useApp, useFormats } from "../../app/context";
import type { Core } from "../../bridge/core";
import type { StorageHistory } from "../../bridge/types";
import { Button, Line, Message, Panel } from "../../shared/controls";
import {
  formatCount,
  formatDate,
  formatMonth,
  formatSize,
  signed,
  signedSize,
  type Formats,
} from "../../shared/format";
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
            text="Neofile notes how much space your folders use at the end of each scan."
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
  const partial = months
    .filter(({ complete }) => !complete)
    .map(({ year, month }) => formatMonth(year, month, formats));
  return (
    <Panel title="Space used by month">
      {months.length > 1 && <Graph months={months} formats={formats} />}
      <Bars uses={uses.map((use) => ({ ...use, icon: ChartLine }))} />
      {partial.length > 0 && (
        <p className="panel-text small muted buttons">
          {`Not every folder was scanned in ${partial.join(", ")}, so the total there leaves some out.`}
        </p>
      )}
    </Panel>
  );
}

const WIDTH = 1000;
const HEIGHT = 280;

/** A line through what was measured. The list under it says the same in words. */
function Graph({ months, formats }: { months: StorageHistory["months"]; formats: Formats }) {
  const values = months.map(({ bytes }) => bytes);
  const most = Math.max(...values);
  const least = Math.min(...values);
  // Some room above and below, so that a small change is still seen.
  const room = (most - least) * 0.25 || most * 0.1 || 1;
  const low = Math.max(0, least - room);
  const high = most + room;
  const x = (at: number) => 70 + (at * (WIDTH - 110)) / (months.length - 1);
  const y = (bytes: number) => 24 + ((high - bytes) * (HEIGHT - 60)) / (high - low);
  const line = values.map((bytes, at) => `${at ? "L" : "M"}${x(at)} ${y(bytes)}`).join("");
  const now = values.at(-1)!;
  const before = values.at(-2)!;
  return (
    <>
      <dl className="storage-figures">
        <div>
          <dt className="muted">Last measured</dt>
          <dd>{formatSize(now)}</dd>
        </div>
        <div>
          <dt className="muted">Since the month before</dt>
          <dd>{signedSize(now - before)}</dd>
        </div>
        <div>
          <dt className="muted">{`Since ${formatMonth(months[0]!.year, months[0]!.month, formats)}`}</dt>
          <dd>{signedSize(now - values[0]!)}</dd>
        </div>
      </dl>
      <svg className="storage-graph" viewBox={`0 0 ${WIDTH} ${HEIGHT}`} aria-hidden>
        {[low, (low + high) / 2, high].map((bytes) => (
          <g key={bytes}>
            <line x1={70} x2={WIDTH - 40} y1={y(bytes)} y2={y(bytes)} />
            <text x={60} y={y(bytes) + 4} textAnchor="end">
              {formatSize(bytes)}
            </text>
          </g>
        ))}
        <path className="area" d={`${line}L${x(months.length - 1)} ${y(low)}L${x(0)} ${y(low)}Z`} />
        <path className="line" d={line} />
        {months.map(({ year, month, bytes }, at) => (
          <g key={`${year}-${month}`}>
            <circle cx={x(at)} cy={y(bytes)} r={5}>
              <title>{`${formatMonth(year, month, formats)}: ${formatSize(bytes)}`}</title>
            </circle>
            {/* Not every month is named when there are many of them. */}
            {(months.length - 1 - at) % Math.ceil(months.length / 8) === 0 && (
              <text x={x(at)} y={HEIGHT - 8} textAnchor="middle">
                {formatMonth(year, month, formats)}
              </text>
            )}
          </g>
        ))}
      </svg>
    </>
  );
}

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
