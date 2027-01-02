import { Trash2 } from "lucide-react";
import { useState } from "react";
import { useApp, useAppState, useSetting } from "../../app/context";
import { Button, Line, Panel, Status } from "../../shared/controls";
import { LONGEST_NAME, MOST_PROFILES, changesFor, readProfiles, takeProfile, writeProfiles } from "../../shared/profiles";

/** Sets of settings with a name, such as Work and Night. */
export function Profiles() {
  const { store } = useApp();
  const { settings } = useAppState();
  const { value, supported, set } = useSetting("general.profiles");
  const [name, setName] = useState("");
  if (!supported) return null;
  const profiles = readProfiles(value);
  const names = Object.keys(profiles);
  const wanted = name.trim();
  const save = (own: string) => set(writeProfiles({ ...profiles, [own]: takeProfile(settings) }));
  const full = names.length >= MOST_PROFILES && !names.includes(wanted);
  return (
    <section className="group" data-setting="general.profiles">
      <h2>Profiles</h2>
      <Panel>
        {names.map((own) => {
          const changes = changesFor(profiles[own] ?? {}, settings);
          return (
            <Line key={own} title={own}>
              {changes.length === 0 ? (
                <Status tone="good">In use</Status>
              ) : (
                <>
                  <Button small aria-label={`Save the settings of now as ${own}`} onClick={() => save(own)}>
                    Update
                  </Button>
                  <Button small aria-label={`Use ${own}`} onClick={() => void store.setSettings(changes)}>
                    Use
                  </Button>
                </>
              )}
              <Button
                look="icon"
                icon={Trash2}
                aria-label={`Delete ${own}`}
                onClick={() => set(writeProfiles(Object.fromEntries(Object.entries(profiles).filter(([each]) => each !== own))))}
              />
            </Line>
          );
        })}
        <form
          className="line"
          onSubmit={(event) => {
            event.preventDefault();
            if (!wanted || full) return;
            save(wanted);
            setName("");
          }}
        >
          <input className="font-box line-text" aria-label="Name of a new profile" placeholder="Name, such as Work or Night" maxLength={LONGEST_NAME} value={name} onChange={(event) => setName(event.target.value)} />
          <Button type="submit" disabled={!wanted || full}>
            {names.includes(wanted) ? "Replace" : "Save as it is now"}
          </Button>
        </form>
      </Panel>
      <p className="small muted">
        {full ? `There is room for ${MOST_PROFILES} profiles. Delete one first.` : "A profile keeps Appearance, Layout, Performance, the sort order and notifications. Privacy, folders and AI stay as they are. Quick actions can switch profiles too."}
      </p>
    </section>
  );
}
