/* oxlint-disable jsx-a11y/prefer-tag-over-role -- a list under a text box has no HTML element of its own */
import { History, Search, X } from "lucide-react";
import { useId, useRef, useState, type KeyboardEvent, type Ref } from "react";
import { createPortal } from "react-dom";
import { Button } from "../shared/controls";
import { readList, withRecent, writeList } from "../features/files/view";
import { useKeys, useSetting } from "./context";

type SearchBoxProps = {
  ref: Ref<HTMLInputElement>;
  text: string;
  onText(text: string): void;
  /** Down moves from the box into the results. */
  onDown(): void;
};

/** Searches while the person types, or on Enter. An empty box offers what was searched for before, if that is remembered. */
export function SearchBox({ ref, text, onText, onDown }: SearchBoxProps) {
  const { show } = useKeys();
  const waits = useSetting("search.instant").value === "enter";
  const remembers = useSetting("search.history").value === "on";
  const stored = useSetting("search.recentList");
  const recent = remembers ? readList<string>(stored.value) : [];
  // What is typed and not searched for yet. A search that came from elsewhere replaces it.
  const [draft, setDraft] = useState<{ over: string; text: string } | null>(null);
  const shown = waits && draft?.over === text ? draft.text : text;
  /** Which of the earlier searches is chosen, or -1 for none of them. Null while the list is closed. */
  const [open, setOpen] = useState<number | null>(null);
  const [place, setPlace] = useState({ left: 0, top: 0, width: 0 });
  const box = useRef<HTMLElement>(null);
  const id = useId();
  const listed = open !== null && shown === "" && recent.length > 0;
  const remember = () => {
    const words = shown.trim();
    if (remembers && words && recent[0] !== words) stored.set(writeList(withRecent(recent, words)));
  };
  const offer = () => {
    const at = box.current?.getBoundingClientRect();
    if (at) setPlace({ left: at.left, top: at.bottom + 4, width: at.width });
    setOpen(-1);
  };
  const change = (next: string) => {
    if (waits && next !== "") setDraft({ over: text, text: next });
    else {
      setDraft(null);
      onText(next);
    }
  };
  const choose = (words: string) => {
    setOpen(null);
    setDraft(null);
    stored.set(writeList(withRecent(recent, words)));
    onText(words);
  };
  function onKeyDown(event: KeyboardEvent) {
    const chosen = listed && open !== null ? recent[open] : undefined;
    if (listed && (event.key === "ArrowDown" || event.key === "ArrowUp")) {
      const step = event.key === "ArrowDown" ? 1 : -1;
      setOpen((open + step + recent.length + (open < 0 && step < 0 ? 1 : 0)) % recent.length);
    } else if (listed && event.key === "Escape") setOpen(null);
    else if (event.key === "Enter" && chosen) choose(chosen);
    else if (event.key === "Enter" && shown !== text) {
      remember();
      onText(shown);
    } else if (event.key === "ArrowDown" || event.key === "Enter") {
      remember();
      setOpen(null);
      onDown();
    } else return;
    event.preventDefault();
  }
  return (
    <search ref={box} className="search-box">
      <Search className="icon" aria-hidden />
      <input
        ref={ref}
        type="text"
        aria-label="Search files by name or folder"
        placeholder="Search files by name or folder"
        spellCheck={false}
        autoComplete="off"
        maxLength={256}
        {...(remembers && {
          role: "combobox",
          "aria-autocomplete": "none" as const,
          "aria-expanded": listed,
          "aria-controls": listed ? id : undefined,
          "aria-activedescendant": listed && open !== null && open >= 0 ? `${id}-${open}` : undefined,
        })}
        value={shown}
        onChange={(event) => {
          offer();
          change(event.target.value);
        }}
        onFocus={offer}
        onBlur={() => {
          setOpen(null);
          remember();
        }}
        onKeyDown={onKeyDown}
      />
      {shown ? <Button look="icon" icon={X} aria-label="Clear the search" onClick={() => change("")} /> : <kbd aria-hidden>{show("search")}</kbd>}
      {listed &&
        createPortal(
          <div className="menu recent-searches" style={place}>
            <div id={id} role="listbox" aria-label="Recent searches">
              {recent.map((words, at) => (
                // The keyboard is handled in the text box.
                // oxlint-disable-next-line jsx-a11y/click-events-have-key-events, jsx-a11y/interactive-supports-focus
                <div
                  key={words}
                  id={`${id}-${at}`}
                  role="option"
                  aria-selected={at === open}
                  // The box keeps the cursor.
                  onPointerDown={(event) => event.preventDefault()}
                  onClick={() => choose(words)}
                >
                  <History className="icon" aria-hidden />
                  <span className="cut">{words}</span>
                </div>
              ))}
            </div>
            <button
              type="button"
              tabIndex={-1}
              className="small"
              onPointerDown={(event) => event.preventDefault()}
              onClick={() => {
                setOpen(null);
                stored.set("none");
              }}
            >
              Forget these
            </button>
          </div>,
          document.body,
        )}
    </search>
  );
}
