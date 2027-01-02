import { useFoundLine } from "./found";
import {
  Activity,
  BookOpen,
  Bookmark,
  CircleCheck,
  Files,
  FolderTree,
  HardDrive,
  LayoutDashboard,
  Lock,
  RotateCcw,
  Search,
  Settings,
  Shield,
  TriangleAlert,
  X,
  type LucideIcon,
} from "lucide-react";
import { useEffect, type ReactNode, type Ref } from "react";
import { Button } from "../shared/controls";
import { formatCount, formatWhen } from "../shared/format";
import { lastPart } from "../shared/paths";
import { PRODUCT_NAME } from "../shared/product";
import { JOB_NAMES, heldText } from "../features/scan-text";
import { Avatar } from "../features/profile/Avatar";
import { Downloads } from "../features/downloads/Downloads";
import { useApp, useAppState, useFormats, useKeys, useSetting, type Screen } from "./context";
import { RAIL_ITEMS, shownOf } from "../shared/arrange";
import { useUsualSizes } from "./panel-sizes";
import { openJobs } from "./store";
import { useLock } from "./use-lock";
import { AskIcon } from "../shared/ask-icon";
import { Busy } from "../features/ask/Busy";

const SCREENS: readonly (readonly [Screen, string, LucideIcon])[] = [
  ["overview", "Overview", LayoutDashboard],
  ["files", "Files", Files],
  ["ask", "Ask", AskIcon],
  ["storage", "Storage", HardDrive],
  ["organise", "Organise", FolderTree],
  ["activity", "Activity", Activity],
  ["privacy", "Privacy", Shield],
  ["collections", "Collections", Bookmark],
  ["knowledge", "Knowledge", BookOpen],
  ["settings", "Settings", Settings],
];

/** The screens the navigation shows, in the person's order. Settings is always there, at its end. */
function useRailScreens() {
  const order = shownOf(useSetting("appearance.railItems").value, RAIL_ITEMS);
  const screens = useScreens();
  return [...order, "settings"].flatMap((id) => screens.filter((each) => each[0] === id));
}

/** The screens this version of the app has, in their order. */
export function useScreens() {
  const { organise, ai } = useAppState();
  return SCREENS.filter(([id]) => (id !== "organise" || organise) && (id !== "ask" || ai));
}

export function Rail({ screen }: { screen: Screen }) {
  const { go } = useApp();
  const screens = useRailScreens();
  const iconsOnly = useSetting("appearance.sidebar").value === "icons";
  return (
    <nav className="rail" aria-label="Screens">
      {screens.map(([id, name, Icon]) => (
        <button
          key={id}
          type="button"
          aria-current={id === screen ? "page" : undefined}
          title={iconsOnly ? name : undefined}
          onClick={() => go(id)}
        >
          <Icon className="icon" aria-hidden />
          <span className={iconsOnly ? "hidden" : undefined}>{name}</span>
        </button>
      ))}
    </nav>
  );
}

type SearchBoxProps = {
  ref: Ref<HTMLInputElement>;
  text: string;
  onText(text: string): void;
  /** Down moves from the box into the results. */
  onDown(): void;
};

export function SearchBox({ ref, text, onText, onDown }: SearchBoxProps) {
  const { show } = useKeys();
  return (
    <search className="search-box">
      <Search className="icon" aria-hidden />
      <input
        ref={ref}
        type="text"
        aria-label="Search files by name or folder"
        placeholder="Search files by name or folder"
        spellCheck={false}
        autoComplete="off"
        maxLength={256}
        value={text}
        onChange={(event) => onText(event.target.value)}
        onKeyDown={(event) => {
          if (event.key !== "ArrowDown" && event.key !== "Enter") return;
          event.preventDefault();
          onDown();
        }}
      />
      {text ? (
        <Button look="icon" icon={X} aria-label="Clear the search" onClick={() => onText("")} />
      ) : (
        <kbd aria-hidden>{show("search")}</kbd>
      )}
    </search>
  );
}

/** Who is using it, and the way to their profile and the lock. */
export function ProfileButton() {
  const { openSettings } = useApp();
  const { profile } = useAppState();
  if (!profile) return null;
  return (
    <button type="button" className="avatar-button" title={profile.name || "Profile"} aria-label={profile.name ? `Profile of ${profile.name}` : "Profile"} onClick={() => openSettings("profile")}>
      <Avatar who={profile} />
    </button>
  );
}

export function StatusBar({ children }: { children?: ReactNode }) {
  const { roots, jobs } = useAppState();
  const formats = useFormats();
  const usualSizes = useUsualSizes();
  const lock = useLock();
  const found = useFoundLine();
  const files = roots.reduce((total, root) => total + root.files, 0);
  const last = Math.max(0, ...roots.map((root) => root.lastScanMs ?? 0));
  const job = openJobs(jobs)[0];
  const folder = roots.find((root) => root.id === job?.rootId);
  return (
    <footer className="status-bar">
      {lock && (
        <button type="button" className="status-look status-lock" aria-label={`Lock ${PRODUCT_NAME}`} title={`Lock ${PRODUCT_NAME}`} onClick={lock}>
          <Lock className="icon" aria-hidden />
        </button>
      )}
      <span>{formatCount(files, "file")} indexed</span>
      <Busy />
      {job ? (
        <span className="status-busy">
          {job.state === "paused"
            ? (heldText(job) ?? JOB_NAMES[job.kind].paused)
            : `${JOB_NAMES[job.kind].doing} ${folder ? lastPart(folder.displayPath) : ""}`.trim()}
        </span>
      ) : (
        last > 0 && <span>Last scan {formatWhen(last, formats)}</span>
      )}
      {usualSizes && (
        <button type="button" className="status-look" title="Put the side menu and the details pane back to their usual width" onClick={usualSizes}>
          <RotateCcw className="icon" aria-hidden />
          Reset panel widths
        </button>
      )}
      <LookingFor />
      {found && <output className="cut">{found}</output>}
      <span className="status-end">{children}</span>
      <span className="with-icon">
        <Lock className="icon" aria-hidden />
        <span className="cut">Your data stays on this PC</span>
      </span>
      <Downloads />
    </footer>
  );
}

/** A search for a file that went away, while it runs and until its answer was seen. It leads back to the page. */
function LookingFor() {
  const { openFormer } = useApp();
  const { looking } = useAppState();
  if (!looking || looking.seen) return null;
  const { text, state, places } = looking;
  const words = {
    looking: `Looking for “${text}”…`,
    done: places.length ? `${formatCount(places.length, "old place")} noticed for “${text}”` : `Nothing noticed about “${text}”`,
    failed: `Could not look for “${text}”`,
  }[state];
  return (
    <button type="button" className="status-look" title="Open Where did my file go?" onClick={() => openFormer()}>
      <Search className="icon" aria-hidden />
      <span className="cut">{words}</span>
    </button>
  );
}

const INFO_MS = 5000;

/** Problems stay until they are closed. Confirmations leave by themselves. */
export function NoticeBar() {
  const { store } = useApp();
  const { notice } = useAppState();
  useEffect(() => {
    if (notice?.kind !== "info") return;
    const timer = setTimeout(store.dismiss, INFO_MS);
    return () => clearTimeout(timer);
  }, [notice, store]);
  return (
    <div className="notices" role={notice?.kind === "error" ? "alert" : "status"}>
      {notice && (
        <div key={notice.id} className={`notice notice-${notice.kind}`}>
          {notice.kind === "error" ? (
            <TriangleAlert className="icon" aria-hidden />
          ) : (
            <CircleCheck className="icon" aria-hidden />
          )}
          <span>{notice.text}</span>
          <Button look="icon" icon={X} aria-label="Close this message" onClick={store.dismiss} />
        </div>
      )}
    </div>
  );
}
