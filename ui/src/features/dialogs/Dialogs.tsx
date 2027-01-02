import { useApp, useAppState, type DialogName } from "../../app/context";
import { useEffect, useState } from "react";
import type { AiModel, ChosenModel, ImportPreview, Root } from "../../bridge/types";
import type { VoiceModel } from "../../bridge/voice";
import { Button, Line, Panel, Switch } from "../../shared/controls";
import { Dialog } from "../../shared/Dialog";
import { formatCount, formatSize } from "../../shared/format";
import { settingText } from "../../shared/settings";
import { Suggest } from "../ask/Suggest";
import { SummaryDialog } from "../ask/Summary";
import { Grouping } from "../collections/Grouping";
import { Extract } from "../documents/Extract";
import { Facts } from "../knowledge/Facts";
import { Tables } from "../documents/Tables";
import { LicenceNotice, PrivacyNotice } from "../onboarding/Legal";
import { Licences } from "../settings/About";
import { Transcribe } from "../files/Transcribe";
import { AppLockDialog } from "../privacy/AppLock";
import { VaultDialog } from "../privacy/VaultDialogs";
import { Confirm } from "./Confirm";
import { ExportData, ExportReport } from "./Export";
import { QuickActions } from "./QuickActions";
import { SettingsBackups, SettingsText } from "./SettingsCopies";
import { SkipRules } from "./SkipRules";

export function Dialogs({ dialog }: { dialog: DialogName | null }) {
  const { showDialog } = useApp();
  const { roots } = useAppState();
  const close = () => showDialog(null);
  const root = dialog && "rootId" in dialog ? roots.find((each) => each.id === dialog.rootId) : undefined;
  // A dialog about a folder that has gone is closed, not only hidden: a folder added later can be given the same number.
  const gone = dialog !== null && "rootId" in dialog && !root;
  useEffect(() => {
    if (gone) showDialog(null);
  }, [gone, showDialog]);
  if (!dialog) return null;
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
    case "grouping":
      return <Grouping file={dialog.file} onClose={close} />;
    case "exportSettings":
      return <ExportSettings onClose={close} />;
    case "exportData":
      return <ExportData activityOnly={dialog.activityOnly ?? false} onClose={close} />;
    case "exportReport":
      return <ExportReport group={dialog.group} onClose={close} />;
    case "importSettings":
      return <ImportSettings preview={dialog.preview} from={dialog.from} onClose={close} />;
    case "settingsText":
      return <SettingsText onClose={close} />;
    case "settingsBackups":
      return <SettingsBackups onClose={close} />;
    case "addModel":
      return <AddModel chosen={dialog.chosen} onClose={close} />;
    case "downloadModel":
      return <DownloadModel model={dialog.model} onClose={close} />;
    case "removeModel":
      return <RemoveModel model={dialog.model} onClose={close} />;
    case "downloadVoice":
      return <DownloadVoice model={dialog.model} onClose={close} />;
    case "removeVoice":
      return <RemoveVoice model={dialog.model} onClose={close} />;
    case "resetSettings":
      return <ResetSettings onClose={close} />;
    case "deleteIndex":
      return <DeleteIndex onClose={close} />;
    case "rebuildIndex":
      return <RebuildIndex onClose={close} />;
    case "tables":
      return <Tables file={dialog.file} onClose={close} />;
    case "transcribe":
      return <Transcribe file={dialog.file} onClose={close} />;
    case "licences":
      return <Licences onClose={close} />;
    case "privacyNotice":
      return <PrivacyNotice onClose={close} />;
    case "licenceNotice":
      return <LicenceNotice onClose={close} />;
    case "facts":
      return <Facts file={dialog.file} onClose={close} />;
    case "suggest":
      return <Suggest file={dialog.file} onClose={close} />;
    case "summary":
      return <SummaryDialog file={dialog.file} onClose={close} />;
    case "vault":
      return <VaultDialog step={dialog.step} onClose={close} />;
    case "appLock":
      return <AppLockDialog step={dialog.step} onClose={close} />;
    case "extract":
      return <Extract plan={dialog.plan} onClose={close} />;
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
      <Panel>
        <Line
          title="Watch for changes"
          detail="Scans this folder by itself soon after something in it changes, while Neofile is open."
        >
          <Switch label="Watch for changes" value={root.watched ? "on" : "off"} onChange={(next) => void store.setWatched(root.id, next === "on")} />
        </Line>
      </Panel>
      <h3>Skipped here</h3>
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

function RemoveFolder({ root, onClose }: { root: Root; onClose(): void }) {
  const { store, go } = useApp();
  return (
    <Confirm
      title={`Remove ${root.displayPath}?`}
      text="Neofile forgets this folder and its index, with the tags, bookmarks and notes of its files. No file on your drive is changed."
      action="Remove folder"
      run={async () => {
        await store.removeFolder(root.id);
        // Without folders there is only one thing to do, and it is there.
        if (store.getState().roots.length === 0) go("overview");
      }}
      onClose={onClose}
    />
  );
}

function RebuildIndex({ onClose }: { onClose(): void }) {
  const { store } = useApp();
  return (
    <Confirm
      title="Rebuild the index?"
      text="Your files are not affected. Neofile keeps the folders, skip rules, settings, saved searches, tags, collections, bookmarks and notes that can still be read, then scans your folders again."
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
      text={`Your files stay where they are. The folder list, skip rules, settings, saved searches, tags, collections, bookmarks, notes and storage history are deleted too. You will need to add folders and scan again before you can search.${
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

const SOURCES = {
  file: { none: "Nothing to import", same: "Your settings are already the same as in that file.", title: "Import these settings?", action: "Import" },
  copy: { none: "Nothing to change", same: "Your settings are already the same as in that copy.", title: "Go back to these settings?", action: "Go back" },
  text: { none: "Nothing to change", same: "The text holds the settings as they are now.", title: "Use these settings?", action: "Use them" },
};

function ImportSettings({ preview, from = "file", onClose }: { preview: ImportPreview; from?: keyof typeof SOURCES | undefined; onClose(): void }) {
  const words = SOURCES[from];
  const { store } = useApp();
  const [weaker, setWeaker] = useState("off");
  const { id, changes, rules } = preview;
  const usual = changes.filter((change) => !change.weaker);
  const asked = changes.filter((change) => change.weaker);
  if (changes.length === 0 && rules.length === 0) {
    return (
      <Dialog title={words.none} onClose={onClose}>
        <p className="muted">{words.same}</p>
        <DoneFooter onClose={onClose} />
      </Dialog>
    );
  }
  return (
    <Confirm
      wide
      title={words.title}
      text="Nothing has changed yet. No folder is added and no skip rule is removed."
      action={words.action}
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

function AddModel({ chosen, onClose }: { chosen: ChosenModel; onClose(): void }) {
  const { store } = useApp();
  const { id, name, purpose, size, licence, folder, free, enoughSpace } = chosen;
  return (
    <Confirm
      title={`Add ${name}?`}
      text="Neofile copies the file to its own folder and checks that it is exactly the one that was tested. Your file stays where it is."
      action="Add model"
      look="main"
      run={() => store.addModel(id)}
      onClose={onClose}
    >
      <Panel>
        <Line title="Used for" detail={purpose === "search" ? "Search by meaning" : "Answers to questions"} />
        <Line
          title="Space"
          detail={`${formatSize(size)} needed${free === null ? "" : `, ${formatSize(free)} free`}${enoughSpace ? "" : ". That is not enough."}`}
        />
        <Line title="Licence" detail={licence} />
        <Line title="Copied to" detail={<span className="path">{folder}</span>} />
      </Panel>
    </Confirm>
  );
}

function DownloadModel({ model, onClose }: { model: AiModel; onClose(): void }) {
  const { store } = useApp();
  const { ai } = useAppState();
  return (
    <Confirm
      title={`Download ${model.name}?`}
      text={`This uses the network. Neofile asks ${model.site} for this one file and sends nothing about you or your files. The file is used only if it is exactly the one that was tested. You can stop and go on later.`}
      action="Download"
      look="main"
      run={() => store.downloadModel(model.id)}
      onClose={onClose}
    >
      <Panel>
        <Line
          title="Size"
          detail={`${formatSize(model.size)}${model.partial > 0 ? `, of which ${formatSize(model.partial)} is here` : ""}`}
        />
        <Line title="Licence" detail={`${model.licence}. ${model.maker}`} />
        <Line title="From" detail={model.site} />
        <Line title="Saved to" detail={<span className="path">{ai?.folder}</span>} />
      </Panel>
    </Confirm>
  );
}

function RemoveModel({ model, onClose }: { model: AiModel; onClose(): void }) {
  const { store } = useApp();
  return (
    <Confirm
      title={`Remove ${model.name}?`}
      text={`Deletes Neofile’s own copy, ${formatSize(model.size)}. A file you added it from stays. ${
        model.purpose === "search" ? "Search by meaning" : "Asking questions"
      } needs a model to work.`}
      action="Remove model"
      run={() => store.removeModel(model.id)}
      onClose={onClose}
    />
  );
}

function DownloadVoice({ model, onClose }: { model: VoiceModel; onClose(): void }) {
  const { store } = useApp();
  return (
    <Confirm
      title={`Download ${model.name}?`}
      text="This uses the network. Neofile asks Hugging Face for the files of this one model and sends nothing about you or your files. They are used only if they are exactly the ones that were tested. You can stop and go on later."
      action="Download"
      look="main"
      run={() => store.downloadVoiceModel(model.id)}
      onClose={onClose}
    >
      <Panel>
        <Line
          title="Size"
          detail={`${formatSize(model.size)}${model.partial > 0 ? `, of which ${formatSize(model.partial)} is here` : ""}`}
        />
        <Line title="Licence" detail={`${model.licence}. ${model.maker}`} />
        {model.licence === "OpenRAIL-M" && (
          <Line
            title="Rules of this licence"
            detail="By using it you agree not to use it to break the law, to harm, deceive or harass people, to pretend to be somebody, or for medical advice. The full text is under Licences in Settings, About."
          />
        )}
      </Panel>
    </Confirm>
  );
}

function RemoveVoice({ model, onClose }: { model: VoiceModel; onClose(): void }) {
  const { store } = useApp();
  return (
    <Confirm
      title={`Remove ${model.name}?`}
      text={`Deletes ${formatSize(model.here ? model.size : model.partial)} from Neofile’s folder. You can download it again.`}
      action="Remove model"
      run={() => store.removeVoiceModel(model.id)}
      onClose={onClose}
    />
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
