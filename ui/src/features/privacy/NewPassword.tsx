import { useState } from "react";
import { SecretField } from "./SecretForm";

/** Two fields for a new password of at least so many letters. */
export function useNewPassword(least: number) {
  const [first, setFirst] = useState("");
  const [again, setAgain] = useState("");
  const long = [...first].length >= least;
  const fields = (focus: boolean) => (
    <>
      <SecretField isNew focus={focus} label={`New password, ${least} letters or more`} value={first} onChange={setFirst} />
      <SecretField isNew label="The same password again" value={again} onChange={setAgain} />
      {again !== "" && first !== again && <p className="small muted">The two are not the same yet.</p>}
      {first !== "" && !long && <p className="small muted">Several words are easier to remember than a short, difficult password.</p>}
    </>
  );
  return { password: first, ready: long && first === again, fields };
}

/** A recovery key in numbered groups, to write down. */
export function KeyGroups({ shown }: { shown: string }) {
  return (
    <ol className="recovery-key" aria-label="Recovery key">
      {shown.split("-").map((group, at) => (
        <li key={`${at + 1} ${group}`}>
          <span className="small muted">{at + 1}</span>
          {group}
        </li>
      ))}
    </ol>
  );
}
