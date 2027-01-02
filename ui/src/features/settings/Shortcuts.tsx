import { Pencil, Search, TriangleAlert } from "lucide-react";
import { useState } from "react";
import { useKeys, useSetting } from "../../app/context";
import { KEY_SETS, SHORTCUTS, USUAL, keyNames, pressed, refusal, writeKeys, type ShortcutId } from "../../app/shortcuts";
import { Button, Line, Panel, Select } from "../../shared/controls";
import { Dialog } from "../../shared/Dialog";

const OWN = "own";

/** Every shortcut, with a way to change those that can be changed. */
export function Shortcuts() {
  const setting = useSetting("shortcuts.keys");
  const { keys } = useKeys();
  const talkKeys = useSetting("voice.talkKeys").value;
  const isOwn = setting.value !== USUAL && !KEY_SETS.some(({ value }) => value === setting.value);
  const [text, setText] = useState("");
  const [changing, setChanging] = useState<ShortcutId | null>(null);
  const words = text.toLowerCase().split(/\s+/).filter(Boolean);
  const shown = SHORTCUTS.filter(({ id, label }) => {
    const all = `${label} ${keyNames(keys[id]).join("+")}`.toLowerCase();
    return words.every((word) => all.includes(word));
  });
  return (
    <section className="group" data-setting="shortcuts.keys">
      <h2>Shortcuts</h2>
      <div className="spread">
        <div className="search-box">
          <Search className="icon" aria-hidden />
          <input aria-label="Find a shortcut" placeholder="Find a shortcut" value={text} onChange={(event) => setText(event.target.value)} />
        </div>
        {setting.supported && (
          <Select
            label="Set of shortcuts"
            value={isOwn ? OWN : setting.value}
            choices={[[USUAL, "Usual"], ...KEY_SETS.map(({ label, value }) => [value, label] as const), ...(isOwn ? [[OWN, "My own"] as const] : [])]}
            onChange={(next) => next !== OWN && setting.set(next)}
          />
        )}
      </div>
      <Panel>
        {shown.map((shortcut) => (
          <Line key={shortcut.id} title={shortcut.label}>
            <KeyCaps keys={shortcut.id === "talk" ? talkKeys : keys[shortcut.id]} />
            {setting.supported && !("fixed" in shortcut) && (
              <Button look="icon" icon={Pencil} aria-label={`Change shortcut: ${shortcut.label}`} onClick={() => setChanging(shortcut.id)} />
            )}
          </Line>
        ))}
        {shown.length === 0 && <Line title="No shortcut matches." />}
      </Panel>
      <p className="small muted">{isOwn && "Another set replaces the keys you chose. "}Shortcuts work only while Neofile is in front. Enter and Esc can’t be changed. The keys for talking are in Voice, which needs to be on.</p>
      {changing && (
        <ChangeShortcut
          id={changing}
          onSave={(next) => setting.set(writeKeys({ ...keys, [changing]: next }))}
          onClose={() => setChanging(null)}
        />
      )}
    </section>
  );
}

function KeyCaps({ keys }: { keys: string }) {
  return (
    <span className="keys">
      {keyNames(keys).map((key) => (
        <kbd key={key}>{key}</kbd>
      ))}
    </span>
  );
}

type ChangeProps = { id: ShortcutId; onSave(keys: string): void; onClose(): void };

function ChangeShortcut({ id, onSave, onClose }: ChangeProps) {
  const { keys } = useKeys();
  const [chosen, setChosen] = useState(keys[id]);
  const shortcut = SHORTCUTS.find((each) => each.id === id);
  const problem = refusal(id, chosen, keys);
  const save = () => {
    onSave(chosen);
    onClose();
  };
  return (
    <Dialog title={`Change shortcut: ${shortcut?.label}`} onClose={onClose}>
      <p className="muted">Press the new keys.</p>
      <input
        readOnly
        className="key-box"
        aria-label="New keys"
        value={keyNames(chosen).join("+")}
        onKeyDown={(event) => {
          // Tab and Esc still move on and close.
          const next = pressed(event);
          if (next === null || ["tab", "shift+tab", "escape"].includes(next)) return;
          event.preventDefault();
          if (next !== "enter") setChosen(next);
          else if (!problem) save();
        }}
      />
      <p className="problem with-icon" role="alert">
        {problem && <TriangleAlert className="icon" aria-hidden />}
        {problem}
      </p>
      <div className="dialog-footer">
        {shortcut && chosen !== shortcut.keys && <Button onClick={() => setChosen(shortcut.keys)}>Use the usual keys</Button>}
        <Button onClick={onClose}>Cancel</Button>
        <Button look="main" disabled={problem !== null || chosen === keys[id]} onClick={save}>
          Save
        </Button>
      </div>
    </Dialog>
  );
}
