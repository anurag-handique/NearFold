import { Bell, Bot, Folder, FolderSync, Gauge, Info, Keyboard, Mic, Search, Settings as Cog, Shield, SunMoon, UserRound, type LucideIcon } from "lucide-react";
import { useState, type ReactNode } from "react";
import { useTheme } from "../../app/appearance";
import { useApp, useAppState, useFormats, useSetting, type SettingsSection } from "../../app/context";
import { Button, Line, Panel, Segments, Select, Switch, Status } from "../../shared/controls";
import { formatCount, formatNumber } from "../../shared/format";
import { SETTINGS, isSupported, type SettingKey } from "../../shared/settings";
import { folderDetail, folderStatus } from "../scan-text";
import { useAddFolder } from "../use-add-folder";
import { RecentPrivacy } from "../recent/RecentPrivacy";
import { ProfileSection } from "../profile/ProfileSection";
import { About } from "./About";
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
      "appearance.detailsPane",
      "appearance.sidebar",
      "appearance.reduceMotion",
    ],
    body: Appearance,
  },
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

type SettingsProps = { section: SettingsSection; onSection(section: SettingsSection): void };

export function Settings({ section, onSection }: SettingsProps) {
  const state = useAppState();
  const { settings } = state;
  const listed = SECTIONS.filter(({ part }) => !part || state[part]).filter(({ keys }) => !keys || keys.some((key) => isSupported(settings, key)));
  const open = listed.find(({ id }) => id === section) ?? listed[0];
  if (!open) return null;
  return (
    <div className="page settings">
      <h1>Settings</h1>
      <nav aria-label="Settings sections">
        {listed.map(({ id, label, icon: Icon }) => (
          <button
            key={id}
            type="button"
            aria-current={id === open.id ? "page" : undefined}
            onClick={() => onSection(id)}
          >
            <Icon className="icon" aria-hidden />
            {label}
          </button>
        ))}
      </nav>
      <div className="settings-body">
        <open.body />
      </div>
    </div>
  );
}

type SettingLineProps = {
  setting: SettingKey;
  detail?: string;
  control: "switch" | "segments" | "select";
};

/** Shows nothing while the core does not support the setting. */
export function SettingLine({ setting, detail, control }: SettingLineProps) {
  const { title } = SETTINGS[setting];
  const { value, supported, choices, set } = useSetting(setting);
  if (!supported) return null;
  const props = { label: title, value, choices, onChange: set };
  return (
    <Line title={title} detail={detail}>
      {control === "switch" && <Switch {...props} />}
      {control === "segments" && <Segments {...props} />}
      {control === "select" && <Select {...props} />}
    </Line>
  );
}

/** A titled panel that disappears when none of its settings are supported. */
function Group({ title, lines }: { title: string; lines: readonly SettingLineProps[] }) {
  const { settings } = useAppState();
  const shown = lines.filter(({ setting }) => isSupported(settings, setting));
  if (shown.length === 0) return null;
  return (
    <section className="group">
      <h2>{title}</h2>
      <Panel>
        {shown.map((line) => (
          <SettingLine key={line.setting} {...line} />
        ))}
      </Panel>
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
        ]}
      />
      <Group
        title="Files"
        lines={[
          {
            setting: "general.doubleClick",
            detail: "Programs and scripts are always shown in their folder, never opened",
            control: "segments",
          },
          { setting: "general.showExtensions", control: "switch" },
          { setting: "general.formats", control: "select" },
        ]}
      />
    </>
  );
}

function Appearance() {
  const { settings } = useAppState();
  return (
    <>
      {isSupported(settings, "appearance.theme") && <ThemeChoice />}
      <section className="group">
        <h2>Colour and size</h2>
        <Panel>
          {isSupported(settings, "appearance.accent") && <AccentChoice />}
          <SettingLine
            setting="appearance.density"
            detail="Compact fits more files on screen"
            control="segments"
          />
          <SettingLine setting="appearance.textSize" control="segments" />
        </Panel>
      </section>
      <Group
        title="Layout"
        lines={[
          { setting: "appearance.detailsPane", control: "switch" },
          { setting: "appearance.sidebar", control: "segments" },
          { setting: "appearance.reduceMotion", control: "select" },
        ]}
      />
    </>
  );
}

function ThemeChoice() {
  const { value, choices, set } = useSetting("appearance.theme");
  return (
    <fieldset className="group themes">
      <legend>Theme</legend>
      {choices.map(([choice, label]) => (
        <label key={choice}>
          <span className="theme-picture" aria-hidden>
            {(choice === "system" ? ["light", "dark"] : [choice]).map((theme) => (
              <span key={theme} className={`theme-half theme-${theme}`}>
                <span className="theme-rail">
                  <i />
                  <i />
                  <i />
                </span>
                <span className="theme-page">
                  <i />
                  <i />
                  <i />
                  <i />
                </span>
              </span>
            ))}
          </span>
          <span className="theme-name">
            <input
              type="radio"
              name="theme"
              className="radio"
              checked={choice === value}
              onChange={() => set(choice)}
            />
            {label}
          </span>
        </label>
      ))}
    </fieldset>
  );
}

function AccentChoice() {
  const { value, choices, set } = useSetting("appearance.accent");
  const theme = useTheme();
  return (
    <Line title="Accent colour">
      <span className="muted" aria-hidden>
        {choices.find(([choice]) => choice === value)?.[1]}
      </span>
      <div className="accents" role="radiogroup" aria-label="Accent colour">
        {choices.map(([choice, label]) => (
          // The attributes give each circle the colour it stands for.
          <input
            key={choice}
            type="radio"
            name="accent"
            data-accent={choice}
            data-theme={theme}
            aria-label={label}
            title={label}
            checked={choice === value}
            onChange={() => set(choice)}
          />
        ))}
      </div>
    </Line>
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
          { setting: "search.sort", control: "select" },
          { setting: "search.includeOffline", control: "switch" },
        ]}
      />
      {texts && (
        <section className="group">
          <h2>Documents</h2>
          <Panel>
            <Line title={title} detail="Includes details of music and videos. The text is kept in the index, which is not encrypted.">
              <Switch
                label={title}
                value={value}
                onChange={(next) => void store.setContents(next === "on")}
              />
            </Line>
            {value === "on" && texts.scans && (
              <Line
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
      <fieldset className="group modes">
        <legend>How hard Nearfold works in the background</legend>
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
          <QuietHours />
        </Panel>
        <p className="small muted">When work waits, Resume lets it go on until the quiet hours are over or the full-screen app is closed.</p>
      </section>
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

const USUAL_HOURS = "09:00-18:00";

function QuietHours() {
  const { value, supported, set } = useSetting("performance.quietHours");
  // Kept while it is switched off, for as long as this page is open.
  const [hours, setHours] = useState(value === "off" ? USUAL_HOURS : value);
  if (!supported) return null;
  const [start = "", end = ""] = hours.split("-");
  const on = value !== "off";
  const change = (next: string) => {
    setHours(next);
    // While a time is being typed it can be incomplete, and no time is quiet if both are the same.
    const [from, to] = next.split("-");
    if (on && from && to && from !== to) set(next);
  };
  return (
    <Line title="Quiet hours" detail={start === end ? "Choose two different times" : "No background work between these times"}>
      <span className="hours">
        <input type="time" aria-label="Quiet from" value={start} onChange={(event) => change(`${event.target.value}-${end}`)} />
        to
        <input type="time" aria-label="Quiet until" value={end} onChange={(event) => change(`${start}-${event.target.value}`)} />
      </span>
      <Switch
        label="Quiet hours"
        value={on ? "on" : "off"}
        onChange={(next) => {
          const usable = start !== "" && end !== "" && start !== end;
          if (next === "on" && !usable) setHours(USUAL_HOURS);
          set(next === "off" ? "off" : usable ? hours : USUAL_HOURS);
        }}
      />
    </Line>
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
        </Panel>
        <p className="small muted">Only while Nearfold is open and you are using another window.</p>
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
