import { useApp, useAppState, type DialogName } from "../../app/context";
import { useState, type ReactNode } from "react";
import { toAppError } from "../../bridge/core";
import type { ImportPreview, Root } from "../../bridge/types";
import { Button, Line, Panel, Switch } from "../../shared/controls";
import { Dialog } from "../../shared/Dialog";
import { formatCount } from "../../shared/format";
import { settingText } from "../../shared/settings";
import { QuickActions } from "./QuickActions";
import { SkipRules } from "./SkipRules";

export function Dialogs({ dialog }: { dialog: DialogName | null }) {
  const { showDialog } = useApp();
  const { roots } = useAppState();
  const close = () => showDialog(null);
  if (!dialog) return null;
  const root = "rootId" in dialog ? roots.find((each) => each.id === dialog.rootId) : undefined;
  switch (dialog.name) {
    case "actions":
      return <QuickActions onClose={close} />;
    case "manage":
      return root ? <ManageFolder root={root} onClose={close} /> : null;
    case "remove":
      return root ? <RemoveFolder root={root} onClose={close} /> : null;
    case "skipRules":
      return (
        <Dialog wide title="Folder names and file types to skip" onClose={close}>
          <SkipRules rootId={null} />
          <DoneFooter onClose={close} />
        </Dialog>
      );
    case "exportSettings":
      return <ExportSettings onClose={close} />;
    case "importSettings":
      return <ImportSettings preview={dialog.preview} onClose={close} />;
    case "resetSettings":
      return <ResetSettings onClose={close} />;
    case "deleteIndex":
      return <DeleteIndex onClose={close} />;
    case "rebuildIndex":
      return <RebuildIndex onClose={close} />;
  }
}

function DoneFooter({ onClose }: { onClose(): void }) {
  return (
    <div className="dialog-footer">
      <Button look="main" onClick={onClose}>
        Done
      </Button>
    </div>
  );
}

function ManageFolder({ root, onClose }: { root: Root; onClose(): void }) {
  const { store, showDialog } = useApp();
  return (
    <Dialog wide title={`Manage ${root.displayPath}`} onClose={onClose}>
      <SkipRules rootId={root.id} />
      <div className="dialog-footer">
        <Button onClick={() => showDialog({ name: "remove", rootId: root.id })}>Remove folder</Button>
        <Button
          disabled={root.status === "scanning" || root.status === "paused"}
          onClick={() => {
            void store.scan([root.id]);
            onClose();
          }}
        >
          {root.status === "unavailable" ? "Check again" : "Scan now"}
        </Button>
        <Button look="main" onClick={onClose}>
          Done
        </Button>
      </div>
    </Dialog>
  );
}

type ConfirmProps = {
  title: string;
  text: string;
  action: string;
  look?: "danger" | "main";
  wide?: boolean;
  run(): Promise<unknown>;
  onClose(): void;
  children?: ReactNode;
};

/** The button says what will happen, and the text says what stays safe. */
function Confirm({ title, text, action, look = "danger", wide = false, run, onClose, children }: ConfirmProps) {
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const confirm = async () => {
    setBusy(true);
    setProblem(null);
    try {
      await run();
      onClose();
    } catch (error) {
      setProblem(toAppError(error).message);
      setBusy(false);
    }
  };
  return (
    <Dialog wide={wide} title={title} onClose={onClose}>
      <p className="muted">{text}</p>
      {children}
      <p className="problem" role="alert">
        {problem}
      </p>
      <div className="dialog-footer">
        <Button disabled={busy} onClick={onClose}>
          Cancel
        </Button>
        <Button look={look} disabled={busy} onClick={() => void confirm()}>
          {action}
        </Button>
      </div>
    </Dialog>
  );
}

function RemoveFolder({ root, onClose }: { root: Root; onClose(): void }) {
  const { store } = useApp();
  return (
    <Confirm
      title={`Remove ${root.displayPath}?`}
      text="Nearfold forgets this folder and its index. No file on your drive is changed."
      action="Remove folder"
      run={() => store.removeFolder(root.id)}
      onClose={onClose}
    />
  );
}

function RebuildIndex({ onClose }: { onClose(): void }) {
  const { store } = useApp();
  return (
    <Confirm
      title="Rebuild the index?"
      text="Your files are not affected. Nearfold keeps the folders, skip rules and settings that can still be read, then scans your folders again."
      action="Rebuild index"
      look="main"
      run={() => store.rebuildIndex()}
      onClose={onClose}
    />
  );
}

function DeleteIndex({ onClose }: { onClose(): void }) {
  const { store } = useApp();
  const { organise } = useAppState();
  return (
    <Confirm
      title="Delete the index?"
      text={`Your files stay where they are. The folder list, skip rules and settings are deleted too. You will need to add folders and scan again before you can search.${
        organise ? " The record of moved files is also deleted, so earlier moves can no longer be undone." : ""
      }`}
      action="Delete index"
      run={() => store.resetIndex()}
      onClose={onClose}
    />
  );
}

function ExportSettings({ onClose }: { onClose(): void }) {
  const { store } = useApp();
  const [rules, setRules] = useState("off");
  return (
    <Confirm
      title="Export settings"
      text="Saves your choices in Settings to a file. Your folders, files and searches are never in it."
      action="Choose where to save"
      look="main"
      run={async () => {
        if (await store.core.exportSettings(rules === "on")) store.notify("info", "The settings were saved.");
      }}
      onClose={onClose}
    >
      <Panel>
        <Line
          title="Include skip rules"
          detail="They can hold names and locations of your folders. Anyone who gets the file can read them."
        >
          <Switch label="Include skip rules" value={rules} onChange={setRules} />
        </Line>
      </Panel>
    </Confirm>
  );
}

function changeLine({ key, from, to }: ImportPreview["changes"][number]) {
  const [title, after] = settingText(key, to);
  return <Line key={key} title={title} detail={`${settingText(key, from)[1]} now, then ${after}`} />;
}

function ImportSettings({ preview, onClose }: { preview: ImportPreview; onClose(): void }) {
  const { store } = useApp();
  const [weaker, setWeaker] = useState("off");
  const { id, changes, rules } = preview;
  const usual = changes.filter((change) => !change.weaker);
  const asked = changes.filter((change) => change.weaker);
  if (changes.length === 0 && rules.length === 0) {
    return (
      <Dialog title="Nothing to import" onClose={onClose}>
        <p className="muted">Your settings are already the same as in that file.</p>
        <DoneFooter onClose={onClose} />
      </Dialog>
    );
  }
  return (
    <Confirm
      wide
      title="Import these settings?"
      text="Nothing has changed yet. No folder is added and no skip rule is removed."
      action="Import"
      look="main"
      run={() => store.applyImport(id, weaker === "on")}
      onClose={onClose}
    >
      <div className="import-list">
        {usual.length > 0 && <Panel>{usual.map(changeLine)}</Panel>}
        {rules.length > 0 && (
          <Panel>
            <Line
              title={`${formatCount(rules.length, "skip rule")} added`}
              detail={
                <span className="path">
                  {rules.map(({ kind, pattern }) => (kind === "extension" ? `*.${pattern}` : pattern)).join(", ")}
                </span>
              }
            />
          </Panel>
        )}
        {asked.length > 0 && (
          <Panel>
            {asked.map(changeLine)}
            <Line title="Change these too" detail="They hide or leave out less than now, so they stay as they are unless you switch this on.">
              <Switch label="Change these too" value={weaker} onChange={setWeaker} />
            </Line>
          </Panel>
        )}
      </div>
    </Confirm>
  );
}

function ResetSettings({ onClose }: { onClose(): void }) {
  const { store } = useApp();
  return (
    <Confirm
      title="Reset all settings?"
      text="Every choice in Settings goes back to how it was at first. Your folders, skip rules and index stay."
      action="Reset settings"
      run={() => store.resetSettings()}
      onClose={onClose}
    />
  );
}
