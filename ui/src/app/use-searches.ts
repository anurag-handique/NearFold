import { useCallback, useEffect, useMemo, useState } from "react";
import { fromSaved, hasFilters, NEW_SEARCH, toSaved, type FileSearch } from "../features/files/query";
import { readFilters, readList, writeList } from "../features/files/view";
import type { SavedChoices } from "../bridge/types";
import { useStoreState } from "./context";
import type { Store } from "./store";

export type Tab = { id: number; search: FileSearch };
/** Every search that is open, and where it is shown. */
export type Places = {
  tabs: readonly Tab[];
  left: number;
  /** The list beside the first. */
  right: number | null;
  active: "left" | "right";
};

export const MOST_TABS = 12;
/** What was typed is stored once the person has stopped for a moment. */
const STORE_MS = 600;

const nextId = (tabs: readonly Tab[]) => Math.max(0, ...tabs.map(({ id }) => id)) + 1;
const activeId = (now: Places) => (now.active === "right" && now.right !== null ? now.right : now.left);

/** The places as they can be with these settings. What does not fit any more goes, and the list where the person was stays. */
export function fitting(now: Places, tabsOn: boolean, split: boolean): Places {
  let { tabs } = now;
  const left = split ? now.left : activeId(now);
  let right = split ? now.right : null;
  if (split && right === null) {
    right = tabs.find(({ id }) => id !== left)?.id ?? nextId(tabs);
    if (!tabs.some(({ id }) => id === right)) tabs = [...tabs, { id: right, search: NEW_SEARCH }];
  }
  if (!tabsOn && tabs.some(({ id }) => id !== left && id !== right)) tabs = tabs.filter(({ id }) => id === left || id === right);
  const active = split ? now.active : "left";
  return tabs === now.tabs && left === now.left && right === now.right && active === now.active ? now : { tabs, left, right, active };
}

/** Shows a tab where the person is, or goes to the side that shows it already. */
export function pick(now: Places, id: number): Places {
  if (id === now.left) return { ...now, active: "left" };
  if (id === now.right) return { ...now, active: "right" };
  return now.active === "right" ? { ...now, right: id } : { ...now, left: id };
}

export function addTab(now: Places): Places {
  if (now.tabs.length >= MOST_TABS) return now;
  const id = nextId(now.tabs);
  return pick({ ...now, tabs: [...now.tabs, { id, search: NEW_SEARCH }] }, id);
}

/** The last one is emptied instead. The tab beside the closed one takes its place. */
export function closeTab(now: Places, id: number): Places {
  const at = now.tabs.findIndex((tab) => tab.id === id);
  if (at < 0) return now;
  if (now.tabs.length <= (now.right === null ? 1 : 2)) {
    return { ...now, tabs: now.tabs.map((tab) => (tab.id === id ? { id, search: NEW_SEARCH } : tab)) };
  }
  const tabs = now.tabs.filter((tab) => tab.id !== id);
  const free = (from: readonly Tab[]) => from.find((tab) => tab.id !== now.left && tab.id !== now.right)?.id;
  const next = free(tabs.slice(at)) ?? free(tabs.slice(0, at).toReversed()) ?? now.left;
  return { ...now, tabs, left: id === now.left ? next : now.left, right: id === now.right ? next : now.right };
}

function first(store: Store): Places {
  const known = (search: FileSearch): FileSearch =>
    store.getState().roots.some(({ id }) => id === search.rootId) ? search : { ...search, rootId: null };
  const kept = store.settingValue("files.tabs") === "keep" ? readList<SavedChoices>(store.settingValue("files.openTabs")) : [];
  const filters = store.settingValue("search.keepFilters") === "on" ? readFilters(store.settingValue("search.lastFilters")) : null;
  const searches = kept.length > 0 ? kept.map((each) => known(fromSaved(each))) : [filters ? known({ ...fromSaved(filters), text: "" }) : NEW_SEARCH];
  return { tabs: searches.map((search, at) => ({ id: at + 1, search })), left: 1, right: null, active: "left" };
}

/** The searches of the Files screen: one, or several in tabs and side by side. */
export function useSearches(store: Store) {
  useStoreState(store);
  const [stored, setPlaces] = useState(() => first(store));
  const tabs = store.settingValue("files.tabs");
  const tabsOn = tabs !== "off";
  const split = store.settingValue("files.split") === "on";
  const now = useMemo(() => fitting(stored, tabsOn, split), [stored, tabsOn, split]);
  const active = activeId(now);
  const search = now.tabs.find(({ id }) => id === active)?.search ?? NEW_SEARCH;

  const open = tabs === "keep" ? writeList(now.tabs.map((tab) => toSaved(tab.search))) : null;
  const filters = { ...search, text: "", inside: false, meaning: false };
  const last = store.settingValue("search.keepFilters") === "on" ? (hasFilters(search) || search.order ? JSON.stringify(toSaved(filters)) : "none") : null;
  useEffect(() => {
    const timer = setTimeout(() => {
      if (open !== null && open !== store.settingValue("files.openTabs")) void store.setSetting("files.openTabs", open);
      if (last !== null && last !== store.settingValue("search.lastFilters")) void store.setSetting("search.lastFilters", last);
    }, STORE_MS);
    return () => clearTimeout(timer);
  }, [store, open, last]);

  // These stay the same functions, whatever is open.
  const change = useCallback(
    (action: (places: Places) => Places) =>
      setPlaces((before) => action(fitting(before, store.settingValue("files.tabs") !== "off", store.settingValue("files.split") === "on"))),
    [store],
  );
  const actions = useMemo(() => {
    const edit = (id: number | null, action: (search: FileSearch) => FileSearch) =>
      change((places) => ({ ...places, tabs: places.tabs.map((tab) => (tab.id === (id ?? activeId(places)) ? { ...tab, search: action(tab.search) } : tab)) }));
    return {
      /** Changes one search, or the one where the person is. */
      edit,
      replace: (next: FileSearch) => edit(null, () => next),
      add: () => change(addTab),
      close: (id: number) => change((places) => closeTab(places, id)),
      pick: (id: number) => change((places) => pick(places, id)),
      next: () =>
        change((places) => {
          const at = places.tabs.findIndex(({ id }) => id === activeId(places));
          return pick(places, places.tabs[(at + 1) % places.tabs.length]!.id);
        }),
    };
  }, [change]);
  return { ...actions, places: now, tabsOn, activeId: active, search };
}

export type Searches = ReturnType<typeof useSearches>;
