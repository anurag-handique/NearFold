import { useState } from "react";
import { useApp, useAppState } from "../../app/context";
import type { ExportChoices, FileGroup, ReportFormat } from "../../bridge/types";
import { Line, Panel, Segments, Switch } from "../../shared/controls";
import { formatCount } from "../../shared/format";
import { Confirm } from "./Confirm";

const PARTS: readonly (readonly [keyof ExportChoices, title: string, detail: string])[] = [
  ["files", "File names, sizes and dates", "Every file in the index"],
  ["text", "Text of documents", "What was read from them. This can make a large file."],
  ["activity", "Activity", "Scans, skipped items and moved files"],
  ["marks", "Tags, collections, bookmarks, notes and saved searches", "What you added yourself"],
  ["settings", "Settings", "Your folders, skip rules and changed settings"],
];
const ALL: ExportChoices = { files: true, text: false, activity: true, marks: true, settings: true };
const ACTIVITY: ExportChoices = { files: false, text: false, activity: true, marks: false, settings: false };

export function ExportData({ activityOnly, onClose }: { activityOnly: boolean; onClose(): void }) {
  const { store } = useApp();
  const { texts } = useAppState();
  const [choices, setChoices] = useState(activityOnly ? ACTIVITY : ALL);
  return (
    <Confirm
      title={activityOnly ? "Export the activity log" : "Export data"}
      text="Saves a copy to a ZIP file with lists that other programs can open. The file is not encrypted: anyone who gets it can read what is in it."
      action="Choose where to save"
      look="main"
      ready={Object.values(choices).some(Boolean)}
      run={async () => {
        if (await store.core.exportData(choices)) store.notify("info", "The export was saved.");
      }}
      stop={() => void store.attempt(() => store.core.cancelExport())}
      onClose={onClose}
    >
      <Panel>
        {PARTS.filter(([part]) => part !== "text" || texts).map(([part, title, detail]) => (
          <Line key={part} title={title} detail={detail}>
            <Switch
              label={title}
              value={choices[part] ? "on" : "off"}
              onChange={(value) => setChoices({ ...choices, [part]: value === "on" })}
            />
          </Line>
        ))}
      </Panel>
    </Confirm>
  );
}

const FORMATS = [
  ["word", "Word"],
  ["pdf", "PDF"],
  ["markdown", "Markdown"],
] as const;

export function ExportReport({ group, onClose }: { group: FileGroup; onClose(): void }) {
  const { store } = useApp();
  const [files, setFiles] = useState("on");
  const [notes, setNotes] = useState("on");
  const [format, setFormat] = useState<ReportFormat>("word");
  return (
    <Confirm
      title={`Export a report on “${group.name}”`}
      text="Saves a document that you can read, change and print. It has no summary: it only holds what you choose here."
      action="Choose where to save"
      look="main"
      ready={files === "on" || notes === "on"}
      run={async () => {
        const missing = await store.core.exportReport(group.id, files === "on", notes === "on", format);
        if (missing === null) return;
        const boxes = `${formatCount(missing, "letter")} could not be written in a PDF and ${missing === 1 ? "is" : "are"} shown as empty boxes. A Word file keeps every letter.`;
        store.notify("info", missing === 0 ? "The report was saved." : `The report was saved. ${boxes}`);
      }}
      onClose={onClose}
    >
      <Panel>
        <Line title="List of files" detail="Names, folders, sizes and dates">
          <Switch label="List of files" value={files} onChange={setFiles} />
        </Line>
        <Line title="Your notes" detail="The notes you wrote about these files">
          <Switch label="Your notes" value={notes} onChange={setNotes} />
        </Line>
        <Line title="Format">
          <Segments label="Format" value={format} choices={FORMATS} onChange={(next) => setFormat(next as ReportFormat)} />
        </Line>
      </Panel>
    </Confirm>
  );
}
