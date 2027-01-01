import { ArrowLeft, ExternalLink, FolderOpen, History, type LucideIcon } from "lucide-react";
import { useApp, useFormats } from "../../app/context";
import type { Core } from "../../bridge/core";
import type { RecentFile, RecentGroup } from "../../bridge/types";
import { Button, Line, Message, Panel } from "../../shared/controls";
import { formatCount, formatWhen } from "../../shared/format";
import { useFileActions } from "../files/use-file-actions";
import { useAnswer } from "../use-answer";

export const askRecent = (core: Core) => core.getRecentFiles();

const PERIODS: Record<RecentGroup["period"], string> = {
  today: "Today",
  yesterday: "Yesterday",
  pastWeek: "Past week",
  earlier: "Past 30 days",
};
export const KINDS: Record<RecentFile["kind"], string> = { opened: "Opened", added: "Added", changed: "Changed" };

/** What was opened from Nearfold, and what changed or arrived, without looking at the disk. */
export function Recent({ onClose }: { onClose(): void }) {
  const { openSettings, openFormer } = useApp();
  const { answer, problem, retry } = useAnswer(askRecent);
  return (
    <div className="page">
      <div className="spread">
        <div className="with-icon">
          <Button look="icon" icon={ArrowLeft} aria-label="Back to the files" onClick={onClose} />
          <h1>Recent files</h1>
        </div>
        <span className="buttons">
          <Button onClick={() => openFormer()}>Where did my file go?</Button>
          <Button onClick={() => openSettings("privacy")}>Choose what is shown</Button>
        </span>
      </div>
      <p className="muted">
        {answer && !answer.remembersOpened
          ? "Files that changed or arrived, as of the last scan. Files you open are not remembered."
          : "Files you opened from Nearfold, and files that changed or arrived, as of the last scan."}
      </p>
      {problem ? (
        <Panel>
          <Message icon={History} tone="warning" title="This could not be read" text={problem}>
            <Button onClick={retry}>Try again</Button>
          </Message>
        </Panel>
      ) : !answer ? (
        <p className="muted">Reading the list…</p>
      ) : answer.groups.length === 0 ? (
        <Panel>
          <Message icon={History} title="Nothing in the past 30 days" text="Files appear here once they are opened, changed or added." />
        </Panel>
      ) : (
        <>
          {answer.often.length > 0 && (
            <Panel title="Opened often">
              {answer.often.map((each) => (
                <Row key={each.file.id} recent={each} />
              ))}
            </Panel>
          )}
          {answer.groups.map((group) => (
            <Panel key={group.period} title={PERIODS[group.period]}>
              {group.files.map((each) => (
                <Row key={each.file.id} recent={each} />
              ))}
              {group.more.map((more) => (
                <Line
                  key={more.displayFolder}
                  title={`${answer.cut ? "At least " : ""}${formatCount(more.files, "more file")}`}
                  detail={<span className="path">{more.displayFolder}</span>}
                />
              ))}
            </Panel>
          ))}
        </>
      )}
    </div>
  );
}

export function Row({ recent: { file, kind, atMs }, icon }: { recent: RecentFile; icon?: LucideIcon }) {
  const actions = useFileActions();
  const formats = useFormats();
  return (
    <Line
      {...(icon && { icon })}
      title={<span className="path">{file.name}</span>}
      detail={
        <>
          {`${KINDS[kind]} ${formatWhen(atMs, formats)}. `}
          <span className="path">{file.displayFolder}</span>
        </>
      }
    >
      <Button look="icon" icon={ExternalLink} aria-label={`Open ${file.name}`} onClick={() => void actions.open(file)} />
      <Button
        look="icon"
        icon={FolderOpen}
        aria-label={`Show ${file.name} in its folder`}
        onClick={() => void actions.reveal(file)}
      />
    </Line>
  );
}
