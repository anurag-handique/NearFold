import { useState } from "react";
import { useSetting } from "../../app/context";
import { Button } from "../../shared/controls";
import { SETTINGS } from "../../shared/settings";

const MOST = 2000;

/** The person's own words about tone and format. They cannot change what the assistant may do. */
export function Preferences() {
  const { value, supported, set } = useSetting("assistant.preferences");
  const [text, setText] = useState(value);
  if (!supported) return null;
  return (
    <div className="preferences" data-setting="assistant.preferences">
      <label htmlFor="assistant-preferences">{SETTINGS["assistant.preferences"].title}</label>
      <textarea
        id="assistant-preferences"
        rows={3}
        maxLength={MOST}
        placeholder="For example: simple words, amounts first"
        value={text}
        onChange={(event) => setText(event.target.value)}
      />
      <div className="spread">
        <p className="small muted">This shapes tone and format only. It never lets the assistant do more.</p>
        <Button small disabled={text.trim() === value} onClick={() => set(text.trim())}>
          Save
        </Button>
      </div>
    </div>
  );
}
