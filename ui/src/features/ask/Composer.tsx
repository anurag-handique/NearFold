import { ArrowUp, ChevronDown, FileText, Folder, Square, Wand, X, type LucideIcon } from "lucide-react";
import { useEffect, useRef, useState, type FormEvent, type KeyboardEvent, type ReactNode } from "react";
import type { FileRow } from "../../bridge/types";
import { FileIcon } from "../../shared/file-types";
import { Menu, type MenuGroups } from "../../shared/Menu";
import { AskIcon } from "../../shared/ask-icon";
import { TalkIcon, TalkInBox, useTalkInBox } from "../voice/Talk";

const MOST_LETTERS = 1000;

export const MODES = [
  ["ask", "Answer a question", AskIcon],
  ["request", "Do something", Wand],
  ["summary", "Summarise a folder", FileText],
] as const;

export type Mode = (typeof MODES)[number][0];

/** Said under every place to ask. */
export const CAUTION = "Neofile AI can make mistakes. Please verify important details against the source.";

/** A small button with only an icon, which opens a list of choices. */
function IconMenu({ label, icon: Icon, groups, marked }: { label: string; icon: LucideIcon; groups: MenuGroups; marked?: boolean }) {
  const button = useRef<HTMLButtonElement>(null);
  const wasOpen = useRef(false);
  const [at, setAt] = useState<{ left: number; top: number } | null>(null);
  return (
    <>
      <button
        ref={button}
        type="button"
        className="composer-icon"
        data-marked={marked || undefined}
        title={label}
        aria-label={label}
        aria-haspopup="menu"
        aria-expanded={at !== null}
        onPointerDown={() => (wasOpen.current = at !== null)}
        onClick={() => {
          // Pressing the button has just closed the menu, so this click must not open it again.
          const box = button.current?.getBoundingClientRect();
          if (!wasOpen.current && box) setAt({ left: box.left, top: box.bottom + 4 });
          wasOpen.current = false;
        }}
      >
        <Icon className="icon" aria-hidden />
      </button>
      {at && <Menu label={label} groups={groups} at={at} onClose={() => setAt(null)} />}
    </>
  );
}

export function ModeMenu({ mode, onMode }: { mode: Mode; onMode(mode: Mode): void }) {
  const [, name, icon] = MODES.find(([value]) => value === mode) ?? MODES[0];
  return (
    <IconMenu
      label={`What to do: ${name}`}
      icon={icon}
      groups={[MODES.map(([value, label, each]) => ({ label, icon: each, checked: value === mode, onSelect: () => onMode(value) }))]}
    />
  );
}

/** The name of the model that answers, which opens the ones that can be chosen. */
export function ModelMenu({ name, groups }: { name: string; groups: MenuGroups }) {
  const button = useRef<HTMLButtonElement>(null);
  const wasOpen = useRef(false);
  const [at, setAt] = useState<{ left: number; top: number } | null>(null);
  const label = `Model for answers: ${name}`;
  return (
    <>
      <button
        ref={button}
        type="button"
        className="composer-model"
        title="Switch model"
        aria-label={label}
        aria-haspopup="menu"
        aria-expanded={at !== null}
        onPointerDown={() => (wasOpen.current = at !== null)}
        onClick={() => {
          const box = button.current?.getBoundingClientRect();
          if (!wasOpen.current && box) setAt({ left: box.left, top: box.bottom + 4 });
          wasOpen.current = false;
        }}
      >
        <span>{name}</span>
        <ChevronDown className="icon" aria-hidden />
      </button>
      {at && <Menu label={label} groups={groups} at={at} onClose={() => setAt(null)} />}
    </>
  );
}

export function FolderMenu({ folders, value, onChange }: { folders: readonly (readonly [string, string])[]; value: string; onChange(value: string): void }) {
  const choices = [["all", "All folders"] as const, ...folders];
  const chosen = choices.find(([id]) => id === value) ?? choices[0]!;
  return (
    <IconMenu
      label={`Folder to look in: ${chosen[1]}`}
      icon={Folder}
      marked={chosen[0] !== "all"}
      groups={[choices.map(([id, label]) => ({ label, checked: id === chosen[0], onSelect: () => onChange(id) }))]}
    />
  );
}

type ComposerProps = {
  label: string;
  placeholder: string;
  text: string;
  onText(text: string): void;
  onSend(): void;
  /** The name of the button that sends. */
  send: string;
  busy?: boolean;
  /** Set while something runs that can be stopped. */
  onStop?: (() => void) | undefined;
  /** The chosen file, which every request is about until it is taken out. */
  file?: FileRow | null;
  onLeaveFile?(): void;
  /** Each new number puts the cursor in the box. */
  focus?: number;
  /** The choices inside the box. */
  children?: ReactNode;
};

/** One box to write in, with what can be chosen for it inside. */
export function Composer({ label, placeholder, text, onText, onSend, send, busy = false, onStop, file, onLeaveFile, focus = 0, children }: ComposerProps) {
  const area = useRef<HTMLTextAreaElement>(null);
  const speaks = useTalkInBox();
  useEffect(() => {
    const box = area.current;
    if (!focus || !box) return;
    box.focus();
    box.setSelectionRange(box.value.length, box.value.length);
  }, [focus]);
  const submit = () => {
    // The button is always blue, so a press with nothing written goes to where it is written.
    if (!text.trim()) area.current?.focus();
    else if (!busy && !onStop) onSend();
  };
  // What was written stays, and is there again afterwards.
  if (speaks) {
    return (
      <div className="composer" data-speaks>
        <TalkInBox />
      </div>
    );
  }
  return (
    <form
      className="composer"
      onSubmit={(event: FormEvent) => {
        event.preventDefault();
        submit();
      }}
    >
      {file && (
        <p className="composer-file">
          <FileIcon extension={file.extension} />
          <span title={file.displayFolder}>{file.name}</span>
          <button type="button" title="Take the file out" aria-label={`Take ${file.name} out`} onClick={onLeaveFile}>
            <X className="icon" aria-hidden />
          </button>
        </p>
      )}
      <textarea
        ref={area}
        aria-label={label}
        placeholder={placeholder}
        rows={2}
        maxLength={MOST_LETTERS}
        value={text}
        onChange={(event) => onText(event.target.value)}
        onKeyDown={(event: KeyboardEvent) => {
          if (event.key !== "Enter" || event.shiftKey || event.nativeEvent.isComposing) return;
          event.preventDefault();
          submit();
        }}
      />
      <div className="composer-bar">
        {children}
        <TalkIcon />
        {onStop ? (
          <button type="button" className="composer-send" title="Stop" aria-label="Stop" onClick={onStop}>
            <Square className="icon" aria-hidden />
          </button>
        ) : (
          <button type="submit" className="composer-send" title={send} aria-label={send} disabled={busy}>
            <ArrowUp className="icon" aria-hidden />
          </button>
        )}
      </div>
    </form>
  );
}
