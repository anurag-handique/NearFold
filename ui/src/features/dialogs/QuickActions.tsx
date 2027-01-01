/* oxlint-disable jsx-a11y/prefer-tag-over-role -- a list driven from a text box has no HTML element of its own */
import {
  Activity,
  Bookmark,
  ChartColumnStacked,
  CircleSlash,
  Copy,
  FileDown,
  Files,
  FolderPlus,
  HardDrive,
  LayoutDashboard,
  Lightbulb,
  Lock,
  MessageCircleQuestionMark,
  Pause,
  Play,
  Scan,
  Search,
  Settings,
  Shield,
  SunMoon,
  type LucideIcon,
} from "lucide-react";
import { useState, type KeyboardEvent } from "react";
import { useTheme } from "../../app/appearance";
import { useApp, useAppState, useKeys, useSetting } from "../../app/context";
import { isActive, openJobs } from "../../app/store";
import { Dialog } from "../../shared/Dialog";
import { useAddFolder } from "../use-add-folder";
import { JOB_NAMES } from "../scan-text";

type Action = { label: string; icon: LucideIcon; keys?: string; run(): void };

/** Everything the app can do right now, found by typing. */
export function QuickActions({ onClose }: { onClose(): void }) {
  const { store, go, openStorage, showDialog } = useApp();
  const { roots, jobs, ai, vault } = useAppState();
  const { show } = useKeys();
  const theme = useSetting("appearance.theme");
  const dark = useTheme() === "dark";
  const addFolder = useAddFolder();
  const [text, setText] = useState("");
  const [at, setAt] = useState(0);
  const job = jobs.find(isActive);
  const open = openJobs(jobs);

  const actions: (Action | false)[] = [
    roots.length > 0 && {
      label: "Scan all folders now",
      icon: Scan,
      run: () => void store.scan(roots.map((root) => root.id)),
    },
    roots.length > 0 && { label: "Show exact copies", icon: Copy, run: () => openStorage("duplicates") },
    roots.length > 0 && { label: "Show the space map", icon: ChartColumnStacked, run: () => openStorage("map") },
    roots.length > 0 && { label: "Show storage suggestions", icon: Lightbulb, run: () => openStorage("suggestions") },
    job !== undefined && {
      label: `${job.state === "paused" ? "Resume" : "Pause"} ${JOB_NAMES[job.kind].short}`,
      icon: job.state === "paused" ? Play : Pause,
      keys: show("pause"),
      run: () => void store.pauseOrResume(),
    },
    open.length > 0 && {
      label:
        open.length > 1 ? "Cancel all jobs" : `Cancel ${JOB_NAMES[open[0]?.kind ?? "scan"].short}`,
      icon: CircleSlash,
      run: () => void store.cancel(open),
    },
    {
      label: dark ? "Switch to light theme" : "Switch to dark theme",
      icon: SunMoon,
      run: () => theme.set(dark ? "light" : "dark"),
    },
    vault?.appLock === true && {
      label: "Lock Nearfold",
      icon: Lock,
      run: () =>
        void store.attempt(async () => {
          await store.core.lockApp();
          store.reload();
        }),
    },
    { label: "Export my data", icon: FileDown, run: () => showDialog({ name: "exportData" }) },
    { label: "Add a folder", icon: FolderPlus, run: addFolder },
    { label: "Go to Overview", icon: LayoutDashboard, keys: show("overview"), run: () => go("overview") },
    { label: "Go to Files", icon: Files, keys: show("files"), run: () => go("files") },
    ai !== null && { label: "Ask a question", icon: MessageCircleQuestionMark, run: () => go("ask") },
    { label: "Go to Storage", icon: HardDrive, keys: show("storage"), run: () => go("storage") },
    { label: "Go to Activity", icon: Activity, keys: show("activity"), run: () => go("activity") },
    { label: "Go to Privacy", icon: Shield, keys: show("privacy"), run: () => go("privacy") },
    { label: "Go to Collections", icon: Bookmark, keys: show("collections"), run: () => go("collections") },
    { label: "Open Settings", icon: Settings, keys: show("settings"), run: () => go("settings") },
  ];
  const words = text.toLowerCase().split(/\s+/);
  const shown = actions.filter(
    (action): action is Action =>
      action !== false && words.every((word) => action.label.toLowerCase().includes(word)),
  );
  const chosen = Math.min(at, shown.length - 1);

  const run = (action: Action | undefined) => {
    if (!action) return;
    onClose();
    action.run();
  };
  function onKeyDown(event: KeyboardEvent) {
    if (event.key === "ArrowDown") setAt((chosen + 1) % shown.length || 0);
    else if (event.key === "ArrowUp") setAt((chosen - 1 + shown.length) % shown.length || 0);
    else if (event.key === "Enter") run(shown[chosen]);
    else return;
    event.preventDefault();
  }

  return (
    <Dialog bare title="Quick actions" onClose={onClose}>
      <div className="search-box">
        <Search className="icon" aria-hidden />
        <input
          role="combobox"
          aria-label="Find an action"
          aria-expanded
          aria-controls="actions"
          aria-activedescendant={shown[chosen] && `action-${chosen}`}
          placeholder="Find an action"
          value={text}
          onChange={(event) => {
            setText(event.target.value);
            setAt(0);
          }}
          onKeyDown={onKeyDown}
        />
      </div>
      <div id="actions" className="actions" role="listbox" aria-label="Actions">
        {shown.map((action, index) => (
          // Focus stays in the box above, which handles the keyboard.
          // oxlint-disable-next-line jsx-a11y/click-events-have-key-events
          <div
            key={action.label}
            id={`action-${index}`}
            role="option"
            tabIndex={-1}
            aria-selected={index === chosen}
            onClick={() => run(action)}
          >
            <action.icon className="icon" aria-hidden />
            <span>{action.label}</span>
            {action.keys && <span className="menu-keys">{action.keys}</span>}
          </div>
        ))}
        {shown.length === 0 && <p className="muted">No action matches.</p>}
      </div>
    </Dialog>
  );
}
