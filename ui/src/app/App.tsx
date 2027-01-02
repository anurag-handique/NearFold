import { LoaderCircle, TriangleAlert } from "lucide-react";
import { useEffect, useEffectEvent, useMemo, useRef, useState, type ReactNode } from "react";
import { Activity } from "../features/activity/Activity";
import { keepForDays } from "../features/ask/history";
import { Ask, type Spoken } from "../features/ask/Ask";
import { Collections } from "../features/collections/Collections";
import { Dialogs } from "../features/dialogs/Dialogs";
import { Lists } from "../features/files/Lists";
import { Knowledge } from "../features/knowledge/Knowledge";
import { NEW_SEARCH } from "../features/files/query";
import { FormerPlaces } from "../features/recent/FormerPlaces";
import { firstRun, Onboarding, type Step } from "../features/onboarding/Onboarding";
import { Organise } from "../features/organise/Organise";
import { Overview } from "../features/overview/Overview";
import { forgetWelcome } from "../features/overview/welcome-sound";
import { Locked } from "../features/privacy/Locked";
import { useLockWatch } from "../features/privacy/use-lock-watch";
import { Privacy } from "../features/privacy/Privacy";
import { Setup } from "../features/profile/Setup";
import { Settings } from "../features/settings/Settings";
import { Storage } from "../features/storage/Storage";
import { CanTalk, TalkBar, TalkButton } from "../features/voice/Talk";
import { Button, Message } from "../shared/controls";
import { settingValue, type SettingKey } from "../shared/settings";
import type { GraphPoint } from "../bridge/documents";
import { nextSize, useAppearance, useNarrow, useSwitchTheme } from "./appearance";
import {
  AppContextValue,
  useApp,
  useAppState,
  useKeys,
  useSetting,
  useStoreState,
  type AppContext,
  type DevPage,
  type DialogName,
  type Screen,
  type SettingsSection,
  type ActivityView,
  type StorageView,
} from "./context";
import { NoticeBar, Rail, StatusBar } from "./Frame";
import { SearchBox } from "./SearchBox";
import { useSearches, type Searches } from "./use-searches";
import { useAway } from "./use-away";
import { SHORTCUTS, screenFor } from "./shortcuts";
import { RailSplitter } from "./panel-sizes";
import { TopBar } from "./TopBar";
import { useShortcuts } from "./use-shortcuts";
import type { State, Store } from "./store";

const SCREENS: readonly string[] = ["overview", "files", "storage", "organise", "activity", "privacy", "collections", "knowledge", "ask", "settings"];

function firstScreen({ settings, organise, ai }: State): Screen {
  const start = settingValue(settings, "general.startScreen");
  const screen = start === "last" ? settingValue(settings, "general.lastScreen") : start;
  if ((screen === "organise" && !organise) || (screen === "ask" && !ai)) return "overview";
  return SCREENS.includes(screen) ? (screen as Screen) : "overview";
}

export function App({ store }: { store: Store }) {
  const { phase, failure } = useStoreState(store);
  useEffect(() => {
    if (phase === "loading") void store.load();
  }, [store, phase]);
  switch (phase) {
    case "loading":
      return <Loading store={store} />;
    case "failed":
      if (failure?.code === "LOCKED") return <LockedPage store={store} />;
      return <Failed store={store} />;
    case "ready":
      return <Ready store={store} />;
  }
}

const nowhere = () => undefined;

function Loading({ store }: { store: Store }) {
  const app = useMemo(
    () => ({ store, go: nowhere, openSettings: nowhere, openStorage: nowhere, openActivity: nowhere, openRecent: nowhere, openFormer: nowhere, openReminders: nowhere, openSearch: nowhere, openAsk: nowhere, openSummary: nowhere, openGraph: nowhere, showDialog: nowhere }),
    [store],
  );
  return (
    <AppContextValue value={app}>
      <Appearance />
      <main className="alone alone-late">
        <Message alone icon={LoaderCircle} title="Opening the index" text="This takes longer after a large scan." />
      </main>
    </AppContextValue>
  );
}

function LockedPage({ store }: { store: Store }) {
  const app = useMemo(
    () => ({ store, go: nowhere, openSettings: nowhere, openStorage: nowhere, openActivity: nowhere, openRecent: nowhere, openFormer: nowhere, openReminders: nowhere, openSearch: nowhere, openAsk: nowhere, openSummary: nowhere, openGraph: nowhere, showDialog: nowhere }),
    [store],
  );
  return (
    <AppContextValue value={app}>
      <Appearance />
      <Locked />
    </AppContextValue>
  );
}

function Failed({ store }: { store: Store }) {
  const { failure } = useStoreState(store);
  const [dialog, showDialog] = useState<DialogName | null>(null);
  const app = useMemo(
    () => ({ store, go: nowhere, openSettings: nowhere, openStorage: nowhere, openActivity: nowhere, openRecent: nowhere, openFormer: nowhere, openReminders: nowhere, openSearch: nowhere, openAsk: nowhere, openSummary: nowhere, openGraph: nowhere, showDialog }),
    [store],
  );
  const damaged = failure?.code === "INDEX_DAMAGED";
  return (
    <AppContextValue value={app}>
      <Appearance />
      <main className="alone">
        <Message
          alone
          icon={TriangleAlert}
          tone="danger"
          title={damaged ? "The index is damaged" : "The index could not be opened"}
          text={failure?.message ?? ""}
        >
          <Button onClick={store.reload}>Try again</Button>
          {damaged && (
            <>
              <Button onClick={() => showDialog({ name: "deleteIndex" })}>Delete index…</Button>
              <Button look="main" onClick={() => showDialog({ name: "rebuildIndex" })}>
                Rebuild index…
              </Button>
            </>
          )}
        </Message>
      </main>
      <Dialogs dialog={dialog} />
    </AppContextValue>
  );
}

/** Starts afresh each time the index is opened, so a deleted index leads back to Welcome. */
function Ready({ store }: { store: Store }) {
  const [isNew] = useState(() => {
    const { settings, roots } = store.getState();
    return settingValue(settings, "general.welcomeDone") !== "on" && roots.length === 0;
  });
  const [welcome, setWelcome] = useState(isNew);
  const [again, setAgain] = useState(false);
  /** The page the development app was asked to show. */
  const [devPage, setDevPage] = useState<DevPage | null>(null);
  // Somebody who used an earlier version has not been asked yet.
  const [setup, setSetup] = useState(() => !store.getState().profile?.finished);
  const [screen, setScreen] = useState(() => firstScreen(store.getState()));
  const [section, setSection] = useState<SettingsSection>("general");
  const [wanted, setWanted] = useState<SettingKey | null>(null);
  const [storageView, setStorageView] = useState<StorageView>("types");
  const [activityView, setActivityView] = useState<ActivityView>("history");
  const [dialog, showDialog] = useState<DialogName | null>(null);
  const searches = useSearches(store);
  const setSearch = searches.replace;
  const [middle, setMiddle] = useState<GraphPoint | null>(null);
  const [overlay, setOverlay] = useState(false);
  const [recent, setRecent] = useState(false);
  /** Files shows where files went, also after a visit to another screen. */
  const [former, setFormer] = useState(false);
  const [reminders, setReminders] = useState(false);
  const [spoken, setSpoken] = useState<Spoken | null>(null);
  const spokenCount = useRef(0);
  const app = useMemo<AppContext>(() => {
    const go = (next: Screen) => {
      setSpoken(null);
      setDevPage(null);
      setRecent(false);
      setReminders(false);
      setScreen(next);
      void store.setSetting("general.lastScreen", next);
    };
    return {
      store,
      go,
      openSettings: (next, setting) => {
        setSection(next);
        setWanted(setting ?? null);
        go("settings");
      },
      openStorage: (next) => {
        setStorageView(next);
        go("storage");
      },
      openActivity: (next) => {
        setActivityView(next);
        go("activity");
      },
      openGraph: (next) => {
        setMiddle(next);
        showDialog(null);
        go("knowledge");
      },
      openAsk: (request, aloud) => {
        go("ask");
        spokenCount.current += 1;
        setSpoken({ request, aloud, number: spokenCount.current });
      },
      openSummary: () => {
        go("ask");
        spokenCount.current += 1;
        setSpoken({ request: null, aloud: false, number: spokenCount.current });
      },
      openFormer: (name) => {
        if (name) void store.look(name);
        go("files");
        setFormer(true);
      },
      openRecent: () => {
        setSearch(NEW_SEARCH);
        setFormer(false);
        go("files");
        setRecent(true);
      },
      openReminders: () => {
        go("knowledge");
        setReminders(true);
      },
      openSearch: (next) => {
        setSearch({ ...NEW_SEARCH, ...next });
        setFormer(false);
        go("files");
      },
      showDialog,
      ...(import.meta.env.DEV && {
        showPage: (page: DevPage) => {
          if (page === "welcome" || page === "start") forgetWelcome();
          if (page === "empty") go("overview");
          setDevPage(page);
          setAgain(page !== "lock" && page !== "empty");
          setWelcome(page !== "lock" && page !== "empty");
        },
      }),
    };
  }, [store, setSearch]);

  // Escape leaves a page that was opened from Developer mode.
  useEffect(() => {
    if (!import.meta.env.DEV || !devPage) return undefined;
    const leave = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      setDevPage(null);
      setWelcome(false);
    };
    window.addEventListener("keydown", leave);
    return () => window.removeEventListener("keydown", leave);
  }, [devPage]);

  useLockWatch(store);
  useAway(store);
  const keeps = settingValue(useStoreState(store).settings, "assistant.history") !== "off";
  useEffect(() => (keeps ? keepForDays(store, store.core) : undefined), [store, keeps]);
  useEffect(() => {
    // A new person's folders have only just been scanned.
    if (!isNew) store.checkOnOpen();
  }, [store, isNew]);

  return (
    <AppContextValue value={app}>
      <Appearance />
      {devPage === "lock" ? (
        <Locked preview={() => setDevPage(null)} />
      ) : welcome ? (
        <FirstRun
          key={devPage}
          from={devPage === "start" || devPage === "profile" || devPage === "folders" || devPage === "scanning" ? devPage : "welcome"}
          again={again}
          onDone={(next) => {
            setWelcome(false);
            // A shortcut can leave the first scan before the profile step is done.
            setSetup(!store.getState().profile?.finished);
            app.go(next);
          }}
        />
      ) : setup ? (
        <>
          <Setup onDone={() => setSetup(false)} />
          <NoticeBar />
        </>
      ) : (
        <Frame
          screen={screen}
          empty={devPage === "empty"}
          searches={searches}
          recent={recent}
          former={former}
          onFormerClose={() => setFormer(false)}
          overlay={overlay}
          onOverlay={setOverlay}
          dialogOpen={dialog !== null}
        >
          {screen === "ask" && <Ask spoken={spoken} />}
          {screen === "knowledge" && <Knowledge reminders={reminders} middle={middle} onMiddle={setMiddle} />}
          {screen === "settings" && <Settings section={section} wanted={wanted} onSection={app.openSettings} onFound={() => setWanted(null)} />}
          {screen === "storage" && <Storage view={storageView} onView={setStorageView} />}
          {screen === "activity" && <Activity view={activityView} onView={setActivityView} />}
        </Frame>
      )}
      <Dialogs dialog={dialog} />
    </AppContextValue>
  );
}

/** Puts the appearance settings on the page. */
function Appearance() {
  useAppearance();
  return null;
}

/** The scanning step promises these two shortcuts, so they work before the rest of the app is shown. */
function FirstRun({ again, from, onDone }: { again: boolean; from: Step; onDone(screen: Screen): void }) {
  const { store } = useApp();
  const { jobs } = useAppState();
  // Without the folder choice no scan belongs to these pages.
  const started = firstRun.folders && jobs.length > 0;
  useShortcuts((keys) => {
    if (!started) return undefined;
    if (keys === "ctrl+k") return () => onDone("files");
    if (keys === "ctrl+shift+p") return () => void store.pauseOrResume();
    return undefined;
  });
  return (
    <>
      <Onboarding again={again} from={from} onDone={() => onDone("overview")} />
      <NoticeBar />
    </>
  );
}

type FrameProps = {
  screen: Screen;
  /** The Overview as it is without folders, for development. */
  empty: boolean;
  searches: Searches;
  /** Files starts with the recent ones. */
  recent: boolean;
  /** Files shows where files went. */
  former: boolean;
  onFormerClose(): void;
  overlay: boolean;
  onOverlay(open: boolean): void;
  dialogOpen: boolean;
  /** The Settings or Storage screen, when it is open. */
  children: ReactNode;
};

function Frame({ screen, empty, searches, recent, former, onFormerClose, overlay, onOverlay, dialogOpen, children }: FrameProps) {
  const { store, go, showDialog, openRecent } = useApp();
  const { roots, ai } = useAppState();
  const { search, tabsOn } = searches;
  const setText = (text: string) => {
    onFormerClose();
    searches.edit(null, (before) => ({ ...before, text }));
  };
  const switchTheme = useSwitchTheme();
  const size = useSetting("appearance.textSize");
  const searchBox = useRef<HTMLInputElement>(null);
  const table = useRef<HTMLDivElement>(null);
  const pane = useSetting("appearance.detailsPane");
  const names = useSetting("appearance.sidebar");
  const narrow = useNarrow() || searches.places.right !== null;
  const { keys } = useKeys();
  const details =
    screen === "files" && !former && roots.length > 0
      ? {
          shown: narrow ? overlay : pane.value === "on",
          toggle: () => (narrow ? onOverlay(!overlay) : pane.set(pane.value === "on" ? "off" : "on")),
        }
      : undefined;

  // Arriving on the Files screen with the shortcut, or straight after the first scan, puts the cursor in the box.
  const goToSearch = () => {
    searchBox.current?.focus();
    searchBox.current?.select();
  };

  // The keys that work in every program. Rust has put the window in front.
  const fromOutside = useEffectEvent(() => {
    if (dialogOpen) return;
    if (screen !== "files") go("files");
    goToSearch();
  });
  useEffect(() => {
    const listen = () => fromOutside();
    window.addEventListener("neofile-search", listen);
    return () => window.removeEventListener("neofile-search", listen);
  }, []);

  useShortcuts((pressedKeys) => {
    if (dialogOpen) return undefined;
    if (pressedKeys === "escape") {
      if (overlay) return () => onOverlay(false);
      if (screen === "files" && search.text) return () => setText("");
      return undefined;
    }
    const id = SHORTCUTS.find((each) => keys[each.id] === pressedKeys)?.id;
    switch (id) {
      case "search":
        return goToSearch;
      case "actions":
        return () => showDialog({ name: "actions" });
      case "details":
        return details?.toggle;
      case "names":
        return () => names.set(names.value === "names" ? "icons" : "names");
      case "recent":
        return openRecent;
      case "newTab":
        return tabsOn && roots.length > 0
          ? () => {
              if (screen !== "files") go("files");
              onFormerClose();
              searches.add();
              goToSearch();
            }
          : undefined;
      case "closeTab":
        return tabsOn && screen === "files" ? () => searches.close(searches.activeId) : undefined;
      case "nextTab":
        return tabsOn && screen === "files" ? searches.next : undefined;
      case "scan":
        return roots.length > 0 ? () => void store.scan(roots.map((root) => root.id)) : undefined;
      case "theme":
        return switchTheme.change;
      case "larger":
        return () => size.set(nextSize(size.value, 1));
      case "smaller":
        return () => size.set(nextSize(size.value, -1));
      case "usualSize":
        return () => size.set("100");
      case "ask":
        return ai ? () => go("ask") : undefined;
      case "pause":
        return () => void store.pauseOrResume();
      default: {
        const next = id && screenFor(id);
        return next && (() => go(next));
      }
    }
  });

  return (
    <CanTalk blocked={dialogOpen}>
      <div className="frame" data-names={names.value}>
        <Rail screen={screen} />
        <RailSplitter />
        <TopBar
          details={details}
          search={
            <SearchBox
              ref={searchBox}
              text={search.text}
              onText={(text) => {
                setText(text);
                if (screen !== "files") go("files");
              }}
              onDown={() => table.current?.focus()}
            />
          }
        />
        <main className="content">
          {screen === "overview" && <Overview empty={empty} />}
          {screen === "files" && former && roots.length > 0 && <FormerPlaces onClose={onFormerClose} />}
          {screen === "files" && !(former && roots.length > 0) && (
            <Lists searches={searches} recent={recent} overlay={overlay} onOverlay={onOverlay} tableRef={table} />
          )}
          {screen === "organise" && <Organise />}
          {screen === "privacy" && <Privacy />}
          {screen === "collections" && <Collections />}
          {children}
        </main>
        <TalkBar />
        <StatusBar>
          <TalkButton />
        </StatusBar>
        <NoticeBar />
      </div>
    </CanTalk>
  );
}
