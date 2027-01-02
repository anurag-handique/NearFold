import { Bell, Bot, Files as FilesIcon, ChevronRight, Folder, FolderSync, Gauge, Info, Keyboard, LayoutPanelLeft, Mic, Search, Settings as Cog, Shield, SunMoon, UserRound, X, type LucideIcon } from "lucide-react";
import { useEffect, useEffectEvent, useRef, useState, type ReactNode } from "react";
import { useApp, useAppState, useFormats, useSetting, type SettingsSection } from "../../app/context";
import { Button, Line, Panel, Select, Switch, Status } from "../../shared/controls";
import { formatCount, formatNumber } from "../../shared/format";
import { SETTINGS, isSupported, settingText, type SettingKey } from "../../shared/settings";
import { folderDetail, folderStatus } from "../scan-text";
import { useAddFolder } from "../use-add-folder";
import { RecentPrivacy } from "../recent/RecentPrivacy";
import { ProfileSection } from "../profile/ProfileSection";
import { About } from "./About";
import { Appearance } from "./Appearance";
import { Group, SettingLine } from "./Group";
import { FilesSection } from "./FilesSection";
import { Hours } from "./Hours";
import { Layout } from "./Layout";
import { Profiles } from "./Profiles";
import { changedIn, findSettings, sectionOf } from "./find";
import { AiSection } from "./AiSection";
import { Schedule, useWatching } from "./Schedule";
import { Shortcuts } from "./Shortcuts";
import { ThisPc } from "./ThisPc";
import { VoiceSection } from "./VoiceSection";

type Section = {
  id: SettingsSection;
  label: string;
  icon: LucideIcon;
  /** The section is listed when the core supports any of these. Without keys it is always listed. */
  keys?: readonly SettingKey[];
  /** Listed only in a version that comes with this. */
  part?: "ai" | "voice";
  body: () => ReactNode;
};

const SECTIONS: readonly Section[] = [
  { id: "profile", label: "Profile and lock", icon: UserRound, body: ProfileSection },
  {
    id: "general",
    label: "General",
    icon: Cog,
    keys: [
      "general.startScreen",
      "general.rememberWindow",
      "general.doubleClick",
      "general.showExtensions",
      "general.formats",
    ],
    body: General,
  },
  {
    id: "appearance",
    label: "Appearance",
    icon: SunMoon,
    keys: [
      "appearance.theme",
      "appearance.accent",
      "appearance.density",
      "appearance.textSize",
      "appearance.reduceMotion",
    ],
    body: Appearance,
  },
  { id: "layout", label: "Layout", icon: LayoutPanelLeft, keys: ["appearance.sidebar", "appearance.detailsPane"], body: Layout },
  { id: "files", label: "Files and previews", icon: FilesIcon, keys: ["files.view"], body: FilesSection },
  {
    id: "search",
    label: "Search",
    icon: Search,
    keys: ["search.sort", "search.includeOffline"],
    body: SearchSection,
  },
  { id: "ai", label: "AI", icon: Bot, part: "ai", body: AiSection },
  { id: "voice", label: "Voice", icon: Mic, part: "voice", body: VoiceSection },
  { id: "folders", label: "Folders and scans", icon: FolderSync, body: FoldersAndScans },
  { id: "performance", label: "Performance", icon: Gauge, keys: ["performance.mode"], body: Performance },
  {
    id: "notifications",
    label: "Notifications",
    icon: Bell,
    keys: ["notify.scanDone", "notify.problems", "notify.showNames"],
    body: Notifications,
  },
  { id: "privacy", label: "Privacy and data", icon: Shield, body: PrivacyAndData },
  { id: "shortcuts", label: "Shortcuts", icon: Keyboard, body: Shortcuts },
  { id: "about", label: "About", icon: Info, body: About },
];

type SettingsProps = {
  section: SettingsSection;
  /** The setting to bring into view. */
  wanted: SettingKey | null;
  onSection(section: SettingsSection, setting?: SettingKey): void;
  onFound(): void;
};

/** Sections where every setting only changes how the app looks and behaves, so that all of it can go back at once. */
const CAN_RESET: readonly SettingsSection[] = ["general", "appearance", "layout", "files", "performance", "notifications"];

export function Settings({ section, wanted, onSection, onFound }: SettingsProps) {
  const state = useAppState();
  const { settings } = state;
  const listed = SECTIONS.filter(({ part }) => !part || state[part]).filter(({ keys }) => !keys || keys.some((key) => isSupported(settings, key)));
  const open = listed.find(({ id }) => id === section) ?? listed[0];
  const [text, setText] = useState("");
  const body = useRef<HTMLDivElement>(null);
  const found = text.trim() ? findSettings(text, (key) => isSupported(settings, key)).filter((key) => listed.some(({ id }) => id === sectionOf(key))) : null;
  // Once the section is there, its line is brought into view and marked for a moment.
  const shown = useEffectEvent(onFound);
  useEffect(() => {
    if (!wanted) return undefined;
    const line = body.current?.querySelector(`[data-setting="${wanted}"]`);
    line?.scrollIntoView({ block: "center" });
    line?.setAttribute("data-found", "");
    line?.querySelector<HTMLElement>("input, select, button:not(.put-back)")?.focus({ preventScroll: true });
    const timer = setTimeout(() => {
      line?.removeAttribute("data-found");
      shown();
    }, 2000);
    return () => clearTimeout(timer);
  }, [wanted]);
  if (!open) return null;
  return (
    <div className="page settings">
      <div className="spread settings-head">
        <h1>Settings</h1>
        <div className="search-box">
          <Search className="icon" aria-hidden />
          <input aria-label="Find a setting" placeholder="Find a setting" value={text} onChange={(event) => setText(event.target.value)} />
          {text && <Button look="icon" icon={X} aria-label="Clear" onClick={() => setText("")} />}
        </div>
      </div>
      <nav aria-label="Settings sections">
        {listed.map(({ id, label, icon: Icon }) => (
          <button
            key={id}
            type="button"
            aria-current={id === open.id && !found ? "page" : undefined}
            onClick={() => {
              setText("");
              onSection(id);
            }}
          >
            <Icon className="icon" aria-hidden />
            {label}
          </button>
        ))}
      </nav>
      <div className="settings-body" ref={body}>
        {found ? (
          <Found
            keys={found}
            labels={new Map(listed.map(({ id, label }) => [id, label]))}
            onOpen={(key) => {
              setText("");
              onSection(sectionOf(key), key);
            }}
          />
        ) : (
          <>
            <open.body />
            {CAN_RESET.includes(open.id) && <ResetSection key={open.id} section={open.id} label={open.label} />}
          </>
        )}
      </div>
    </div>
  );
}

/** Puts back everything on one page, after one more click. */
function ResetSection({ section, label }: { section: SettingsSection; label: string }) {
  const { store } = useApp();
  const { settings } = useAppState();
  const [sure, setSure] = useState(false);
  const changed = changedIn(section, settings);
  if (changed.length === 0) return null;
  const count = formatCount(changed.length, "setting");
  return (
    <section className="group">
      <Panel>
        <Line title={sure ? `Put back ${count}?` : `Reset ${label}`} detail={sure ? "This cannot be undone" : `${count} changed on this page`}>
          {sure && <Button onClick={() => setSure(false)}>Keep them</Button>}
          <Button
            onClick={() => {
              if (sure) void store.setSettings(changed.map((key) => [key, SETTINGS[key].fallback] as const));
              setSure(!sure);
            }}
          >
            {sure ? "Put back" : "Reset this page"}
          </Button>
        </Line>
      </Panel>
    </section>
  );
}

type FoundProps = { keys: readonly SettingKey[]; labels: ReadonlyMap<SettingsSection, string>; onOpen(key: SettingKey): void };

function Found({ keys, labels, onOpen }: FoundProps) {
  const { settings } = useAppState();
  return (
    <section className="group">
      <h2>{keys.length === 0 ? "No setting matches" : formatCount(keys.length, "setting")}</h2>
      {keys.length === 0 && <p className="muted">Try another word, such as “colour”, “zoom” or “battery”.</p>}
      {keys.length > 0 && (
        <Panel>
          {keys.map((key) => {
            const [title, value] = settingText(key, settings[key] ?? "");
            return (
              <button key={key} type="button" className="line found-setting" onClick={() => onOpen(key)}>
                <span className="line-text">
                  <span>{title}</span>
                  <span className="small muted">{labels.get(sectionOf(key))}</span>
                </span>
                <span className="muted cut">{value}</span>
                <ChevronRight className="icon" aria-hidden />
              </button>
            );
          })}
        </Panel>
      )}
    </section>
  );
}

function General() {
  return (
    <>
      <Group
        title="Startup"
        lines={[
          { setting: "general.startScreen", control: "select" },
          { setting: "general.rememberWindow", control: "switch" },
          { setting: "general.autostart", detail: "With the next setting on, no window opens by itself", control: "switch" },
          { setting: "general.keepRunning", detail: "Scheduled scans and watched folders go on. Quit with the icon by the clock.", control: "switch" },
          { setting: "general.openKeys", detail: "Brings Neofile to the front, ready to type. It must be running.", control: "select" },
        ]}
      />
      <Group
        title="Files"
        lines={[
          { setting: "general.clicks", detail: "With one click, press anywhere else on the line to select", control: "segments" },
          {
            setting: "general.doubleClick",
            detail: "Programs and scripts are always shown in their folder, never opened",
            control: "segments",
          },
          { setting: "general.showExtensions", control: "switch" },
          { setting: "general.formats", control: "select" },
          { setting: "general.clock", control: "select" },
          { setting: "general.sizeUnits", control: "select" },
        ]}
      />
      <Profiles />
    </>
  );
}

function SearchSection() {
  const { store } = useApp();
  const { texts } = useAppState();
  const { value } = useSetting("search.contents");
  const { title } = SETTINGS["search.contents"];
  const scans = useSetting("scan.ocr");
  const photos = useSetting("scan.photos");
  return (
    <>
      <Group
        title="Results"
        lines={[
          { setting: "search.instant", control: "segments" },
          { setting: "search.sort", control: "select" },
          { setting: "search.pageSize", detail: "More follow as you scroll", control: "segments" },
          { setting: "search.includeOffline", control: "switch" },
        ]}
      />
      <Group
        title="Names"
        lines={[
          { setting: "search.matchCase", detail: "Only for names of files and folders", control: "switch" },
          { setting: "search.wholeWords", detail: "Only for names. “car” then does not find “card”.", control: "switch" },
        ]}
      />
      <Group
        title="Remember"
        lines={[
          { setting: "search.history", detail: "The last 20, under the empty search box. Switching this off forgets them.", control: "switch" },
          { setting: "search.keepFilters", detail: "Type, size, date, folder and order, without the words", control: "switch" },
        ]}
      />
      {texts && (
        <section className="group">
          <h2>Documents</h2>
          <Panel>
            <Line setting="search.contents" title={title} detail="Includes details of music and videos. The text is kept in the index, which is not encrypted.">
              <Switch
                label={title}
                value={value}
                onChange={(next) => void store.setContents(next === "on")}
              />
            </Line>
            {value === "on" && texts.scans && (
              <Line
                setting="scan.ocr"
                title={SETTINGS["scan.ocr"].title}
                detail="Finds words in scanned PDFs. Slower, and some words may be wrong."
              >
                <Select
                  label={SETTINGS["scan.ocr"].title}
                  value={scans.value}
                  choices={scans.choices}
                  onChange={(next) => void store.setScans(next)}
                />
              </Line>
            )}
            {value === "on" && texts.scans && scans.value !== "off" && photos.supported && (
              <Line
                setting="scan.photos"
                title={SETTINGS["scan.photos"].title}
                detail="JPG and PNG, in the same languages. A few seconds each, so thousands take hours."
              >
                <Switch
                  label={SETTINGS["scan.photos"].title}
                  value={photos.value}
                  onChange={(next) => void store.setPhotos(next === "on")}
                />
              </Line>
            )}
            {value === "on" && (
              <Line
                title={`${formatCount(texts.read, "file")} can be searched`}
                detail={[
                  texts.partial > 0 && `${formatNumber(texts.partial)} with some text missing.`,
                  texts.problems > 0 && `${formatNumber(texts.problems)} could not be read. See Activity.`,
                ]
                  .filter(Boolean)
                  .join(" ")}
              />
            )}
          </Panel>
          <p className="small muted">Switching off search inside documents removes their text from the index at once.</p>
        </section>
      )}
    </>
  );
}

function FoldersAndScans() {
  const { showDialog } = useApp();
  const { roots, jobs } = useAppState();
  const formats = useFormats();
  const addFolder = useAddFolder();
  const watching = useWatching();
  return (
    <>
      <section className="group">
        <div className="spread">
          <h2>Folders</h2>
          <Button small icon={Folder} onClick={addFolder}>
            Add folders
          </Button>
        </div>
        <Panel>
          {roots.length === 0 && <Line title="No folders added" />}
          {roots.map((root) => (
            <Line
              key={root.id}
              title={<span className="path">{root.displayPath}</span>}
              detail={`${folderDetail(root, formats)}${root.watched ? `. ${watching.get(root.id) ?? "Watched for changes"}` : ""}`}
            >
              <Status tone={folderStatus(root, jobs).tone}>{folderStatus(root, jobs).text}</Status>
              <Button
                look="link"
                aria-label={`Manage ${root.displayPath}`}
                onClick={() => showDialog({ name: "manage", rootId: root.id })}
              >
                Manage
              </Button>
            </Line>
          ))}
        </Panel>
      </section>
      <section className="group">
        <h2>When to scan</h2>
        <Panel>
          <SettingLine setting="scan.onOpen" control="switch" />
          <Schedule />
        </Panel>
      </section>
      <section className="group">
        <h2>What to skip</h2>
        <Panel>
          <SettingLine
            setting="scan.skipSystem"
            detail="Turning this off adds many files that you did not make"
            control="switch"
          />
          <SettingLine setting="scan.skipHidden" control="switch" />
          <Line title="Folder names and file types" detail="Such as node_modules, .git and .tmp">
            <Button
              look="link"
              aria-label="Edit folder names and file types"
              onClick={() => showDialog({ name: "skipRules" })}
            >
              Edit
            </Button>
          </Line>
          <Line
            title="Links and files stored only in the cloud"
            detail="Links are never followed. Cloud files are listed but never downloaded."
          >
            <span className="muted">Always</span>
          </Line>
        </Panel>
        <p className="small muted">Changes here take effect at the next scan.</p>
      </section>
    </>
  );
}

const MODES: Record<string, string> = {
  eco: "Reads one file or folder at a time and rests in between. Best on battery or an older PC.",
  balanced: "Gives way when you or other apps need the PC.",
  performance: "Does not give way, so jobs finish sooner while other apps are busy. Fans may get louder.",
};

function Performance() {
  const { value, choices, set } = useSetting("performance.mode");
  return (
    <>
      <fieldset className="group modes" data-setting="performance.mode">
        <legend>How hard Neofile works in the background</legend>
        {choices.map(([choice, label]) => (
          <label key={choice}>
            <input
              type="radio"
              name="mode"
              className="radio"
              aria-describedby={`mode-${choice}`}
              checked={choice === value}
              onChange={() => set(choice)}
            />
            {label}
            <span id={`mode-${choice}`} className="small muted">
              {MODES[choice]}
            </span>
          </label>
        ))}
        <p className="small muted">
          This is about scanning, reading documents and finding copies. A change applies at once; the number of files
          read together changes with the next job.
        </p>
      </fieldset>
      <section className="group">
        <h2>Switch automatically</h2>
        <Panel>
          <SettingLine setting="performance.ecoOnBattery" control="switch" />
          <SettingLine
            setting="performance.pauseFullScreen"
            detail="Games, films and presentations"
            control="switch"
          />
          <SettingLine setting="performance.pauseBattery" detail="While it is not charging" control="select" />
          <Hours setting="performance.quietHours" name="Quiet" usual="09:00-18:00" detail="No background work between these times" />
        </Panel>
        <p className="small muted">When work waits, Resume lets it go on until the quiet hours are over or the full-screen app is closed.</p>
      </section>
      <Group
        title="Processor and storage"
        lines={[
          { setting: "performance.cores", detail: "For scanning and finding copies, from the next job on", control: "segments" },
          { setting: "performance.indexLimit", detail: "It shows as an alert. Nothing is removed.", control: "select" },
        ]}
      />
      <Group
        title="Memory"
        lines={[
          {
            setting: "performance.memoryLimit",
            detail:
              "The most each program that reads documents may use. With less, large files may be left out or read in part. With more, they are tried again at the next scan.",
            control: "select",
          },
        ]}
      />
      <ThisPc />
    </>
  );
}

function Notifications() {
  return (
    <>
      <section className="group">
        <h2>Tell me when</h2>
        <Panel>
          <SettingLine setting="notify.scanDone" detail="Or a check for copies. Long means a minute or more." control="switch" />
          <SettingLine
            setting="notify.problems"
            detail="Items that could not be read, unfinished jobs, a damaged index"
            control="switch"
          />
          <SettingLine setting="notify.sound" control="switch" />
          <Hours setting="notify.quiet" name="No notifications" usual="22:00-07:00" detail="They are not shown later either. Alerts stay in Activity." />
        </Panel>
        <p className="small muted">Only while Neofile is open and you are using another window.</p>
      </section>
      <section className="group">
        <h2>Privacy</h2>
        <Panel>
          <SettingLine setting="notify.showNames" detail="They can appear on a locked screen" control="switch" />
        </Panel>
      </section>
    </>
  );
}

function PrivacyAndData() {
  const { store, go, showDialog } = useApp();
  const importSettings = () =>
    void store.attempt(async () => {
      const preview = await store.core.chooseImport();
      if (preview) showDialog({ name: "importSettings", preview });
    });
  return (
    <>
    <RecentPrivacy />
    <section className="group">
      <h2>Stored on this PC</h2>
      <Panel>
        <SettingLine setting="privacy.clearOnClose" detail="Files opened from Neofile, searches, last filters and open tabs" control="switch" />
        <SettingLine setting="privacy.blurAway" detail="For when others can see your screen" control="switch" />
        <SettingLine setting="privacy.redactLogs" control="switch" />
        <Line title="Where the index is, and what can use the network">
          <Button look="link" onClick={() => go("privacy")}>
            Open Privacy
          </Button>
        </Line>
        <Line title="Export or import settings" detail="A small file for another PC. It does not hold your folders.">
          <Button small aria-label="Export settings" onClick={() => showDialog({ name: "exportSettings" })}>
            Export…
          </Button>
          <Button small aria-label="Import settings" onClick={importSettings}>
            Import…
          </Button>
        </Line>
        <SettingLine setting="general.backup" detail="On this PC, only when something changed. The last 10 are kept." control="select" />
        <Line title="Copies of the settings" detail="Make one now, or go back to an earlier one">
          <Button small aria-label="Show copies of the settings" onClick={() => showDialog({ name: "settingsBackups" })}>
            Show…
          </Button>
        </Line>
        <Line title="Edit settings as text" detail="You see every change before it is made">
          <Button small aria-label="Edit settings as text" onClick={() => showDialog({ name: "settingsText" })}>
            Edit…
          </Button>
        </Line>
        <Line title="Reset all settings" detail="Folders, skip rules and the index stay">
          <Button small aria-label="Reset all settings" onClick={() => showDialog({ name: "resetSettings" })}>
            Reset…
          </Button>
        </Line>
        <Line title="Delete the index" detail="Your files are not touched">
          <Button small look="danger" onClick={() => showDialog({ name: "deleteIndex" })}>
            Delete…
          </Button>
        </Line>
      </Panel>
    </section>
    </>
  );
}
