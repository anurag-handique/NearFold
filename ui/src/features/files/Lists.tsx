import { Plus, X } from "lucide-react";
import type { Ref } from "react";
import { useAppState, useKeys } from "../../app/context";
import { MOST_TABS, type Searches } from "../../app/use-searches";
import type { Root } from "../../bridge/types";
import { Button } from "../../shared/controls";
import { FILE_TYPES } from "../../shared/file-types";
import { lastPart } from "../../shared/paths";
import { Files } from "./Files";
import type { FileSearch } from "./query";

type ListsProps = {
  searches: Searches;
  recent: boolean;
  overlay: boolean;
  onOverlay(open: boolean): void;
  tableRef: Ref<HTMLDivElement>;
};

/** The Files screen: one list, or two beside each other, with a tab for every open search. */
export function Lists({ searches, recent, overlay, onOverlay, tableRef }: ListsProps) {
  const { places, tabsOn, activeId, edit, pick } = searches;
  const list = (id: number, split: boolean) => {
    const search = places.tabs.find((tab) => tab.id === id)?.search;
    const active = id === activeId;
    return (
      search && (
        <Files
          key={id}
          search={search}
          recent={recent && active}
          split={split}
          active={active}
          onChange={(change) => edit(id, (before) => ({ ...before, ...change }))}
          overlay={overlay}
          onOverlay={onOverlay}
          tableRef={active ? tableRef : null}
        />
      )
    );
  };
  if (!tabsOn && places.right === null) return list(places.left, false);
  return (
    <div className="lists">
      {tabsOn && <Tabs searches={searches} />}
      <div className="lists-sides" data-split={places.right !== null || undefined}>
        {[places.left, places.right].map(
          (id, side) =>
            id !== null && (
              // Working in a list makes it the one that the search box is about.
              // oxlint-disable-next-line jsx-a11y/no-static-element-interactions
              <div
                key={side === 0 ? "left" : "right"}
                className="lists-side"
                data-active={id === activeId || undefined}
                onFocusCapture={() => id !== activeId && pick(id)}
                onPointerDownCapture={() => id !== activeId && pick(id)}
              >
                {list(id, places.right !== null)}
              </div>
            ),
        )}
      </div>
    </div>
  );
}

/** What a search is about, in a few words. */
export function tabName(search: FileSearch, roots: readonly Root[]): string {
  const root = roots.find(({ id }) => id === search.rootId);
  const parts = [
    search.text.trim(),
    FILE_TYPES.find(({ id }) => id === search.type)?.label,
    search.size?.label,
    search.date?.label,
    root && lastPart(root.displayPath),
  ].filter(Boolean);
  return parts.join(", ") || "All files";
}

function Tabs({ searches }: { searches: Searches }) {
  const { places, activeId, pick, close, add } = searches;
  const { roots } = useAppState();
  const { show } = useKeys();
  return (
    <nav className="tabs" aria-label="Open searches">
      {places.tabs.map(({ id, search }) => {
        const name = tabName(search, roots);
        return (
          <span
            key={id}
            className="tab"
            data-shown={id === places.left || id === places.right || undefined}
            // The middle button closes a tab, as in a browser.
            onAuxClick={(event) => event.button === 1 && close(id)}
          >
            <button type="button" className="cut" aria-current={id === activeId || undefined} title={name} onClick={() => pick(id)}>
              {name}
            </button>
            <Button look="icon" icon={X} aria-label={`Close ${name}`} onClick={() => close(id)} />
          </span>
        );
      })}
      <Button look="icon" icon={Plus} aria-label="New tab" title={`New tab (${show("newTab")})`} disabled={places.tabs.length >= MOST_TABS} onClick={add} />
    </nav>
  );
}
