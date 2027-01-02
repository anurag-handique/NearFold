/* oxlint-disable jsx-a11y/prefer-tag-over-role -- a list driven from a text box has no HTML element of its own */
import {
  Activity,
  Bookmark,
  ChartColumnStacked,
  CircleSlash,
  Copy,
  FileDown,
  Files,
  FileText,
  FolderPlus,
  FolderTree,
  HardDrive,
  LayoutDashboard,
  Lightbulb,
  Lock,
  Pause,
  Play,
  RefreshCw,
  Search,
  Settings,
  Shield,
  SunMoon,
  type LucideIcon,
} from "lucide-react";
import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import { useSwitchTheme } from "../../app/appearance";
import { useApp, useAppState, useKeys } from "../../app/context";
import { isActive, openJobs } from "../../app/store";
import { Dialog } from "../../shared/Dialog";
import { PRODUCT_NAME } from "../../shared/product";
import { useAddFolder } from "../use-add-folder";
import { JOB_NAMES } from "../scan-text";
import { changesFor, readProfiles } from "../../shared/profiles";
import { SETTINGS, isSupported, type SettingKey } from "../../shared/settings";
import { findSettings, isHarmless, sectionOf } from "../settings/find";
import { AskIcon } from "../../shared/ask-icon";

const GROUPS = ["Do", "Go to", "App", "Settings"] as const;
/** So many lines of settings at most. A longer word finds the rest. */
const MOST_SETTINGS = 12;

type Action = { group: (typeof GROUPS)[number]; label: string; icon: LucideIcon; keys?: string; run(): void };

/** Everything the app can do right now, found by typing. */
export function QuickActions({ onClose }: { onClose(): void }) {
  const { store, go, openSettings, openStorage, openSummary, showDialog } = useApp();
  const { roots, jobs, ai, organise, vault, settings } = useAppState();
  const { show } = useKeys();
  const switchTheme = useSwitchTheme();
  const addFolder = useAddFolder();
  const [text, setText] = useState("");
  const [at, setAt] = useState(0);
  const job = jobs.find(isActive);
  const open = openJobs(jobs);

  const some = roots.length > 0;
  const actions: (Action | false)[] = [
    some && { group: "Do", label: "Scan all folders now", icon: RefreshCw, keys: show("scan"), run: () => void store.scan(roots.map((root) => root.id)) },
    job !== undefined && {
      group: "Do",
      label: `${job.state === "paused" ? "Resume" : "Pause"} ${JOB_NAMES[job.kind].short}`,
      icon: job.state === "paused" ? Play : Pause,
      keys: show("pause"),
      run: () => void store.pauseOrResume(),
    },
    open.length > 0 && {
      group: "Do",
      label: open.length > 1 ? "Cancel all jobs" : `Cancel ${JOB_NAMES[open[0]?.kind ?? "scan"].short}`,
      icon: CircleSlash,
      run: () => void store.cancel(open),
    },
    { group: "Do", label: "Add folders", icon: FolderPlus, run: addFolder },
    some && ai !== null && { group: "Do", label: "Ask a question", icon: AskIcon, keys: show("ask"), run: () => go("ask") },
    some && ai !== null && { group: "Do", label: "Summarise a folder", icon: FileText, run: openSummary },
    some && organise && { group: "Do", label: "Organise files", icon: FolderTree, run: () => go("organise") },
    some && { group: "Do", label: "Find copies", icon: Copy, run: () => openStorage("duplicates") },
    { group: "Go to", label: "Overview", icon: LayoutDashboard, keys: show("overview"), run: () => go("overview") },
    { group: "Go to", label: "Files", icon: Files, keys: show("files"), run: () => go("files") },
    { group: "Go to", label: "Storage", icon: HardDrive, keys: show("storage"), run: () => go("storage") },
    some && { group: "Go to", label: "Space map", icon: ChartColumnStacked, run: () => openStorage("map") },
    some && { group: "Go to", label: "Storage suggestions", icon: Lightbulb, run: () => openStorage("suggestions") },
    { group: "Go to", label: "Activity", icon: Activity, keys: show("activity"), run: () => go("activity") },
    { group: "Go to", label: "Privacy", icon: Shield, keys: show("privacy"), run: () => go("privacy") },
    { group: "Go to", label: "Collections", icon: Bookmark, keys: show("collections"), run: () => go("collections") },
    { group: "Go to", label: "Settings", icon: Settings, keys: show("settings"), run: () => go("settings") },
    { group: "App", label: switchTheme.label, icon: SunMoon, keys: show("theme"), run: switchTheme.change },
    { group: "App", label: "Export my data", icon: FileDown, run: () => showDialog({ name: "exportData" }) },
    vault?.appLock === true && {
      group: "App",
      label: `Lock ${PRODUCT_NAME}`,
      icon: Lock,
      run: () =>
        void store.attempt(async () => {
          await store.core.lockApp();
          store.reload();
        }),
    },
  ];
  const words = text.toLowerCase().trim().split(/\s+/);
  const possible = actions.filter((action): action is Action => action !== false);
  const has = (label: string) => words.every((word) => label.toLowerCase().includes(word));
  const matching = (before: string) =>
    possible.filter(({ group, label }) => words.every((word) => ` ${group} ${label}`.toLowerCase().includes(before + word)));
  // "st" means Storage, not the middle of "question". Only when no word starts with it may it be anywhere.
  const starting = matching(" ");
  const own = starting.length > 0 ? starting : matching("");
  // Settings come last, and only once something is typed, so that the list stays short.
  const shown = text.trim().length < 3 ? own : [...own, ...settingActions().slice(0, MOST_SETTINGS)];
  const chosen = Math.min(at, shown.length - 1);
  function settingActions(): Action[] {
    const profiles = readProfiles(store.settingValue("general.profiles"));
    const use = Object.entries(profiles).flatMap(([name, profile]): Action[] => {
      const changes = changesFor(profile, settings);
      return has(`profile ${name}`) && changes.length > 0 ? [{ group: "Settings", label: `Use the profile ${name}`, icon: Settings, run: () => void store.setSettings(changes) }] : [];
    });
    const choices = (Object.keys(SETTINGS) as SettingKey[])
      .filter((key) => isHarmless(key) && isSupported(settings, key))
      .flatMap((key) => {
        const { title, choices: each } = SETTINGS[key];
        return each
          .filter(([value, name]) => value !== store.settingValue(key) && value !== "custom" && has(`${title} ${name}`))
          .map(([value, name]): Action => ({ group: "Settings", label: `${title}: ${name}`, icon: Settings, run: () => void store.setSetting(key, value) }));
      });
    const places = findSettings(text, (key) => isSupported(settings, key)).map((key): Action => ({
      group: "Settings",
      label: `${SETTINGS[key].title}…`,
      icon: Settings,
      run: () => openSettings(sectionOf(key), key),
    }));
    // A few words that name one choice mean that choice. Otherwise the way to the setting comes first.
    return choices.length <= 4 ? [...use, ...choices, ...places] : [...use, ...places, ...choices];
  }
  const list = useRef<HTMLDivElement>(null);
  const id = useId();
  // The heading of the first group comes into view with its first line.
  useEffect(() => {
    if (chosen === 0) list.current?.scrollTo?.({ top: 0 });
    else list.current?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" });
  }, [chosen]);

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
      <div className="actions-find">
        <Search className="icon" aria-hidden />
        <input
          role="combobox"
          aria-label="Find an action"
          aria-expanded
          aria-controls="actions"
          aria-activedescendant={shown[chosen] && `action-${chosen}`}
          autoComplete="off"
          spellCheck={false}
          placeholder="What do you want to do?"
          value={text}
          onChange={(event) => {
            setText(event.target.value);
            setAt(0);
          }}
          onKeyDown={onKeyDown}
        />
        <kbd aria-hidden>Esc</kbd>
      </div>
      <div ref={list} id="actions" className="actions" role="listbox" aria-label="Actions">
        {GROUPS.map((group) => {
          const inGroup = shown.filter((action) => action.group === group);
          if (inGroup.length === 0) return null;
          return (
            <div key={group} role="group" aria-labelledby={`${id} ${group}`.replaceAll(" ", "-")}>
              <p id={`${id} ${group}`.replaceAll(" ", "-")}>{group === "App" ? PRODUCT_NAME : group}</p>
              {inGroup.map((action) => {
                const index = shown.indexOf(action);
                return (
                  // Focus stays in the box above, which handles the keyboard.
                  // oxlint-disable-next-line jsx-a11y/click-events-have-key-events
                  <div
                    key={action.label}
                    id={`action-${index}`}
                    className="action"
                    role="option"
                    tabIndex={-1}
                    aria-selected={index === chosen}
                    // One line is marked, whether the mouse or the keys chose it. The list moving under a still mouse does not count.
                    onPointerMove={() => setAt(index)}
                    onClick={() => run(action)}
                  >
                    <action.icon className="icon" aria-hidden />
                    <span>{action.label}</span>
                    {action.keys && <kbd>{action.keys}</kbd>}
                  </div>
                );
              })}
            </div>
          );
        })}
      </div>
      {shown.length === 0 && <p className="actions-none muted">Nothing matches “{text.trim()}”.</p>}
    </Dialog>
  );
}
