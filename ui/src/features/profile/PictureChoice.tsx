import { ImagePlus } from "lucide-react";
import { useId, useState, type ReactNode } from "react";
import { useApp } from "../../app/context";
import { toAppError } from "../../bridge/core";
import type { Picture } from "../../bridge/profile";
import { Button } from "../../shared/controls";
import { Avatar, ICONS } from "./Avatar";
import { shrink } from "./photo";

type PictureChoiceProps = {
  name: string;
  value: Picture | null;
  onChange(picture: Picture | null): void;
  /** On the page of the first steps: the picture is shown large at the top, and these come between it and the choices. */
  children?: ReactNode;
};

/** The first letter, a photo from this PC, or one of the ready-made pictures. */
export function PictureChoice({ name, value, onChange, children }: PictureChoiceProps) {
  const { store } = useApp();
  const group = useId();
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const pick = async () => {
    setBusy(true);
    setProblem(null);
    try {
      const bytes = await store.core.choosePicture();
      if (bytes.byteLength > 0) {
        const jpeg = await shrink(bytes).catch(() => null);
        if (jpeg) onChange({ kind: "photo", jpeg });
        else setProblem("That picture could not be read. Choose another.");
      }
    } catch (error) {
      setProblem(toAppError(error).message);
    }
    setBusy(false);
  };

  const choices: (readonly [label: string, picture: Picture | null])[] = [
    ["First letter of your name", null],
    ...(value?.kind === "photo" ? [["Your photo", value] as const] : []),
    ...ICONS.map(([icon, label]) => [label, { kind: "icon", name: icon }] as const),
  ];
  const same = (picture: Picture | null) =>
    picture?.kind === value?.kind && (picture?.kind !== "icon" || (value?.kind === "icon" && value.name === picture.name));
  const pictures = (
    <div className="pictures" role="radiogroup" aria-label="Picture">
      {choices.map(([label, picture]) => (
        <label key={label} title={label}>
          <input type="radio" name={group} aria-label={label} checked={same(picture)} onChange={() => onChange(picture)} />
          <Avatar who={{ name, picture }} />
        </label>
      ))}
    </div>
  );
  const photo = (
    <Button small={!children} icon={ImagePlus} disabled={busy} onClick={() => void pick()}>
      Choose a photo…
    </Button>
  );
  const alert = problem && (
    <p className="problem" role="alert">
      {problem}
    </p>
  );
  if (children) {
    return (
      <>
        <div className="profile-top">
          <Avatar who={{ name, picture: value }} size="large" />
          {photo}
        </div>
        {alert}
        {children}
        <div className="secret-field">
          <span aria-hidden>Picture</span>
          {pictures}
        </div>
      </>
    );
  }
  return (
    <div className="picture-choice">
      {pictures}
      {photo}
      {alert}
    </div>
  );
}
