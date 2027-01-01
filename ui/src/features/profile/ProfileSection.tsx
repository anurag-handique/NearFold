import { useState } from "react";
import { useApp, useAppState } from "../../app/context";
import type { Profile } from "../../bridge/profile";
import { Line, Panel } from "../../shared/controls";
import { AppLock } from "../privacy/AppLock";
import { Avatar } from "./Avatar";
import { PictureChoice } from "./PictureChoice";
import { BirthDate, LONGEST_NAME } from "./fields";

/** In Settings: who uses Nearfold, and what opens it. */
export function ProfileSection() {
  const { profile } = useAppState();
  return (
    <>
      {profile && (
        <section className="group">
          <h2>Profile</h2>
          <Edit profile={profile} />
        </section>
      )}
      <section className="group">
        <h2>Lock</h2>
        <AppLock />
      </section>
    </>
  );
}

/** Text is saved when the person leaves the field, like every other text in Settings. */
function Edit({ profile }: { profile: Profile }) {
  const { store } = useApp();
  const [name, setName] = useState(profile.name);
  const [birthDate, setBirthDate] = useState(profile.birthDate);
  const save = (change: Partial<Omit<Profile, "finished">>) => void store.attempt(() => store.saveProfile(change));
  return (
    <Panel>
      <Line mark={<Avatar who={profile} size="large" />} title={profile.name || "No name yet"} detail="Only on this PC. Deleting the index keeps it." />
      <Line title="Name">
        <input
          className="profile-input"
          type="text"
          aria-label="Name"
          spellCheck={false}
          maxLength={LONGEST_NAME}
          value={name}
          onChange={(event) => setName(event.target.value)}
          onBlur={() => {
            if (name.trim() === "") setName(profile.name);
            else if (name !== profile.name) save({ name });
          }}
        />
      </Line>
      <Line title="Date of birth" detail="Optional. Used only to wish you a happy birthday.">
        <span className="profile-input">
          <BirthDate label="Date of birth" value={birthDate} onChange={setBirthDate} onBlur={() => birthDate !== profile.birthDate && save({ birthDate })} />
        </span>
      </Line>
      <div className="line">
        <PictureChoice name={profile.name} value={profile.picture} onChange={(picture) => save({ picture })} />
      </div>
    </Panel>
  );
}
