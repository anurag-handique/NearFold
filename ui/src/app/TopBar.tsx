import { Bell, Copy, DoorOpen, FileDown, FileText, FolderPlus, FolderTree, Lock, Moon, PanelRight, PanelRightDashed, Pause, Play, RefreshCw, Settings, Sun, Zap } from "lucide-react";
import { Fragment, useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { Button } from "../shared/controls";
import { Menu, type MenuGroups } from "../shared/Menu";
import { PRODUCT_NAME } from "../shared/product";
import { findAlerts } from "../features/activity/find-alerts";
import { JOB_NAMES } from "../features/scan-text";
import { useAddFolder } from "../features/use-add-folder";
import { useSwitchTheme } from "./appearance";
import { useApp, useAppState, useKeys, useSetting, type DevPage, type Screen } from "./context";
import { ProfileButton, useScreens } from "./Frame";
import { useRailMode, useUsualSizes } from "./panel-sizes";
import { RailFull, RailIcons, RailSmall } from "./rail-icons";
import { shownOf, TOOLBAR_ITEMS } from "../shared/arrange";
import { screenFor, SHORTCUTS } from "./shortcuts";
import { isActive, openJobs } from "./store";
import { useLock } from "./use-lock";
import { appWindow } from "../bridge/core";
import { TITLE_BAR_SLOT } from "./TitleBar";
import { AskIcon } from "../shared/ask-icon";

/** The details pane beside the files. Only Files has one, so elsewhere there is no button for it. */
export type DetailsPane = { shown: boolean; toggle(): void } | undefined;

/** The search box with what belongs beside it: in the title bar where the app draws one, else in a row of its own. */
export function TopBar({ search, details }: { search: ReactNode; details: DetailsPane }) {
  const slot = document.getElementById(TITLE_BAR_SLOT);
  const menus = useMenus(details);
  if (!slot) {
    return (
      <div className="top">
        {search}
        <ProfileButton />
      </div>
    );
  }
  return createPortal(
    <>
      <MenuBar menus={menus} />
      {search}
      <BarEnd details={details} />
    </>,
    slot,
  );
}

/** The three looks of the navigation. */
function useRailChoices(): MenuGroups[number] {
  const [now, set] = useRailMode();
  const { show } = useKeys();
  return [
    { label: "Icons only", icon: RailIcons, checked: now === "icons", keys: show("names"), onSelect: () => set("icons") },
    { label: "Small, names below", icon: RailSmall, checked: now === "small", onSelect: () => set("small") },
    { label: "Full, names beside", icon: RailFull, checked: now === "full", onSelect: () => set("full") },
  ];
}

/** Each press gives the navigation its next size. Its icon is the size it has now. */
function RailButton() {
  const choices = useRailChoices();
  const now = choices.findIndex((choice) => choice.checked);
  const next = choices[(now + 1) % choices.length];
  const icon = choices[now]?.icon;
  if (!icon || !next) return null;
  const name = `Side menu: ${choices[now]?.label.toLowerCase()}`;
  return <Button look="icon" icon={icon} aria-label={name} title={`${name}. Click for ${next.label.toLowerCase()}`} onClick={next.onSelect} />;
}

/** Pause and Resume take its place while something runs. */
function ScanButton() {
  const { store } = useApp();
  const { roots, jobs } = useAppState();
  if (roots.length === 0) return null;
  const job = openJobs(jobs)[0];
  const paused = job?.state === "paused";
  const name = job ? (paused ? "Resume" : "Pause") : "Scan now";
  return (
    <Button
      look="icon"
      icon={job ? (paused ? Play : Pause) : RefreshCw}
      aria-label={name}
      title={name}
      onClick={() => void (job ? store.pauseOrResume() : store.scan(roots.map((root) => root.id)))}
    />
  );
}

function BarEnd({ details }: { details: DetailsPane }) {
  const { go, openActivity, showDialog } = useApp();
  const { roots, jobs } = useAppState();
  const { dark, label: other, change } = useSwitchTheme();
  const alerts = findAlerts(roots, jobs).length;
  const { show } = useKeys();
  const pane = details?.shown ? "Hide the details pane" : "Show the details pane";
  const bell = alerts > 0 ? `Alerts (${alerts})` : "Alerts";
  const shown = shownOf(useSetting("appearance.toolbar").value, TOOLBAR_ITEMS);
  const parts = {
    scan: <ScanButton />,
    rail: <RailButton />,
    pane: details && (
        <Button
          look="icon"
          className="bar-pane"
          data-shown={details.shown || undefined}
          icon={details.shown ? PanelRight : PanelRightDashed}
          aria-label={pane}
          title={`${pane} (${show("details")})`}
          onClick={details.toggle}
        />
      ),
    // In a narrow window these two are only in the menus.
    actions: <Button look="icon" className="bar-wide" icon={Zap} aria-label="Quick actions" title={`Quick actions (${show("actions")})`} onClick={() => showDialog({ name: "actions" })} />,
    theme: <Button look="icon" className="bar-wide" icon={dark ? Sun : Moon} aria-label={other} title={other} onClick={change} />,
    alerts: <Button look="icon" className="bar-bell" data-news={alerts > 0 || undefined} icon={Bell} aria-label={bell} title={bell} onClick={() => openActivity("alerts")} />,
  };
  return (
    <div className="bar-end" data-tauri-drag-region>
      {shown.map((id) => (
        <Fragment key={id}>{parts[id]}</Fragment>
      ))}
      <span className="bar-line" aria-hidden />
      <Button look="icon" icon={Settings} aria-label="Open Settings" title={`Settings (${show("settings")})`} onClick={() => go("settings")} />
      <span className="bar-line" aria-hidden />
      <ProfileButton />
    </div>
  );
}

const DEV_PAGES: readonly (readonly [DevPage, string])[] = [
  ["welcome", "Welcome"],
  ["start", "Get started"],
  ["profile", "Profile and password"],
  ["lock", "Lock screen"],
  ["empty", "Start page without folders"],
  ["folders", "Choose folders (hidden)"],
  ["scanning", "First scan (hidden)"],
];

function useMenus(details: DetailsPane): readonly (readonly [string, MenuGroups])[] {
  const { store, go, openSettings, openStorage, openSummary, showDialog, showPage } = useApp();
  const { roots, jobs, organise, ai } = useAppState();
  const lock = useLock();
  const { show } = useKeys();
  const addFolder = useAddFolder();
  const rail = useRailChoices();
  const usualSizes = useUsualSizes();
  const switchTheme = useSwitchTheme();
  const screens = useScreens();
  const job = jobs.find(isActive);
  const some = roots.length > 0;
  const keysOf = (screen: Screen) => {
    const id = SHORTCUTS.find((each) => screenFor(each.id) === screen)?.id;
    return id ? { keys: show(id) } : {};
  };
  return [
    [
      "Actions",
      [
        [
          { label: "Add folders…", icon: FolderPlus, onSelect: addFolder },
          ...(some ? [{ label: "Scan all folders now", icon: RefreshCw, onSelect: () => void store.scan(roots.map((root) => root.id)) }] : []),
          ...(job
            ? [
                {
                  label: `${job.state === "paused" ? "Resume" : "Pause"} ${JOB_NAMES[job.kind].short}`,
                  icon: job.state === "paused" ? Play : Pause,
                  keys: show("pause"),
                  onSelect: () => void store.pauseOrResume(),
                },
              ]
            : []),
        ],
        some
          ? [
              ...(ai
                ? [
                    { label: "Ask a question", icon: AskIcon, onSelect: () => go("ask") },
                    { label: "Summarise a folder", icon: FileText, onSelect: openSummary },
                  ]
                : []),
              ...(organise ? [{ label: "Organise files", icon: FolderTree, onSelect: () => go("organise") }] : []),
              { label: "Find copies", icon: Copy, onSelect: () => openStorage("duplicates") },
            ]
          : [],
        [{ label: "Export my data…", icon: FileDown, onSelect: () => showDialog({ name: "exportData" }) }],
        // Only in the development app: the pages that cannot be opened again in a build.
        import.meta.env.DEV && showPage ? [{ label: "Developer mode", more: [DEV_PAGES.map(([page, name]) => ({ label: name, onSelect: () => showPage(page) }))] }] : [],
        [
          ...(lock ? [{ label: `Lock ${PRODUCT_NAME}`, icon: Lock, onSelect: lock }] : []),
          { label: "Exit", icon: DoorOpen, onSelect: appWindow.close },
        ],
      ],
    ],
    [
      "View",
      [
        rail,
        [
          ...(details ? [{ label: details.shown ? "Hide the details pane" : "Show the details pane", keys: show("details"), onSelect: details.toggle }] : []),
          ...(usualSizes ? [{ label: "Reset panel widths", onSelect: usualSizes }] : []),
        ],
        [{ label: switchTheme.label, onSelect: switchTheme.change }],
        [{ label: "Appearance settings", onSelect: () => openSettings("appearance") }],
      ],
    ],
    ["Go", [screens.map(([id, label]) => ({ label, ...keysOf(id), onSelect: () => go(id) }))]],
    [
      "Help",
      [
        [
          { label: "Quick actions…", keys: show("actions"), onSelect: () => showDialog({ name: "actions" }) },
          { label: "Keyboard shortcuts", onSelect: () => openSettings("shortcuts") },
        ],
        [{ label: `About ${PRODUCT_NAME}`, onSelect: () => openSettings("about") }],
      ],
    ],
  ];
}

/** How long an open menu waits for a pointer that slipped off it. */
const LEAVE_MS = 250;

/** Actions, View, Go and Help. Pointing at one opens it. A press keeps it open, and then the arrow keys work in it, as in any Windows app. */
function MenuBar({ menus }: { menus: readonly (readonly [string, MenuGroups])[] }) {
  const bar = useRef<HTMLDivElement>(null);
  const [shown, setShown] = useState<{ index: number; hovered: boolean; at: { left: number; top: number } } | null>(null);
  const open = shown?.index ?? null;
  const leaving = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => () => clearTimeout(leaving.current), []);
  const button = (index: number) => bar.current?.querySelectorAll<HTMLElement>(":scope > button")[index];
  const setOpen = (index: number, hovered: boolean) => {
    const box = button(index)?.getBoundingClientRect();
    if (box) setShown({ index, hovered, at: { left: box.left, top: box.bottom + 4 } });
  };
  const close = () => setShown(null);
  const current = open === null ? undefined : menus[open];

  function onKeyDown(event: KeyboardEvent) {
    const step = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
    const at = open ?? menus.findIndex((_, index) => button(index) === document.activeElement);
    if (!step || at < 0) return;
    event.preventDefault();
    const next = (at + step + menus.length) % menus.length;
    button(next)?.focus();
    if (open !== null) setOpen(next, false);
  }

  return (
    // The keys bubble up from the buttons and from the open menu.
    // oxlint-disable-next-line jsx-a11y/no-static-element-interactions
    <div
      ref={bar}
      className="menu-bar"
      data-tauri-drag-region
      onKeyDown={onKeyDown}
      onPointerEnter={() => clearTimeout(leaving.current)}
      onPointerLeave={() => {
        if (shown?.hovered) leaving.current = setTimeout(close, LEAVE_MS);
      }}
    >
      {menus.map(([name], index) => (
        <button
          key={name}
          type="button"
          aria-haspopup="menu"
          aria-expanded={open === index}
          onPointerEnter={(event) => {
            if (event.pointerType === "mouse" && open !== index) setOpen(index, shown?.hovered ?? true);
          }}
          onClick={() => (shown?.index === index && !shown.hovered ? close() : setOpen(index, false))}
          onKeyDown={(event) => {
            if (event.key !== "ArrowDown") return;
            event.preventDefault();
            setOpen(index, false);
          }}
        >
          {name}
        </button>
      ))}
      {current && shown && (
        <Menu
          key={`${current[0]} ${shown.hovered}`}
          label={current[0]}
          groups={current[1]}
          at={shown.at}
          hovered={shown.hovered}
          keep=".menu-bar > button"
          onClose={close}
        />
      )}
    </div>
  );
}
