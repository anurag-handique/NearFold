import { useMemo } from "react";
import { useAppState, useSetting } from "../../app/context";
import type { GroupBy, SearchQuery } from "../../bridge/types";
import type { FileSearch } from "./query";
import { knownFolders, readSorts, writeSorts } from "./view";

const USUAL_PAGE = "100";

/** What Settings adds to every search for names. Only what differs from usual, so that most searches stay as they are. */
export function useSearchChoices(): Partial<SearchQuery> {
  const group = useSetting("files.group").value as GroupBy;
  const matchCase = useSetting("search.matchCase").value === "on";
  const wholeWords = useSetting("search.wholeWords").value === "on";
  const limit = useSetting("search.pageSize").value;
  return useMemo(
    () => ({
      ...(group !== "none" && { group }),
      ...(matchCase && { matchCase }),
      ...(wholeWords && { wholeWords }),
      ...(limit !== USUAL_PAGE && { limit: Number(limit) }),
    }),
    [group, matchCase, wholeWords, limit],
  );
}

/** The order chosen in an approved folder, when the person wants each folder to keep its own. */
export function useFolderOrder(search: FileSearch, onChange: (change: Partial<FileSearch>) => void) {
  const on = useSetting("files.sortByFolder").value === "on";
  const stored = useSetting("files.folderSorts");
  const { roots } = useAppState();
  const sorts = useMemo(() => (on ? readSorts(stored.value) : null), [on, stored.value]);
  const own = (search.rootId !== null && sorts?.get(search.rootId)) || null;
  return {
    search: useMemo(() => (own && !search.order ? { ...search, order: own } : search), [search, own]),
    onChange: (change: Partial<FileSearch>) => {
      if (!sorts) return onChange(change);
      const rootId = change.rootId === undefined ? search.rootId : change.rootId;
      // The order of one folder is not taken along to another.
      if (rootId !== search.rootId) return onChange({ order: null, ...change });
      if (change.order && rootId !== null) stored.set(writeSorts(knownFolders(new Map(sorts).set(rootId, change.order), roots)));
      return onChange(change);
    },
  };
}
