import { useApp, useAppState, type DialogName } from "../../app/context";
import { useState } from "react";
import { toAppError } from "../../bridge/core";
import type { Root } from "../../bridge/types";
import { Button } from "../../shared/controls";
import { Dialog } from "../../shared/Dialog";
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
  run(): Promise<unknown>;
  onClose(): void;
};

/** The button says what will happen, and the text says what stays safe. */
function Confirm({ title, text, action, look = "danger", run, onClose }: ConfirmProps) {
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
    <Dialog title={title} onClose={onClose}>
      <p className="muted">{text}</p>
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
  return (
    <Confirm
      title="Delete the index?"
      text="Your files stay where they are. The folder list, skip rules and settings are deleted too. You will need to add folders and scan again before you can search."
      action="Delete index"
      run={() => store.resetIndex()}
      onClose={onClose}
    />
  );
}
