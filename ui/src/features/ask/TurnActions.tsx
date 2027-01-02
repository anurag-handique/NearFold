import { Check, Copy, Pencil, RotateCcw, Share2, Volume2, type LucideIcon } from "lucide-react";
import { useEffect, useState } from "react";
import { useApp, useSetting } from "../../app/context";
import { spokenText } from "../../shared/lists";
import { SaveQuestion } from "./SavedQuestions";

const COPIED_MS = 2000;

type TurnActionsProps = {
  /** Whose words these are. */
  of: "request" | "answer";
  /** What is copied and shared. */
  text: string;
  /** What is read aloud, if that is less. */
  spoken?: string;
  /** Puts the words back into the box. */
  onEdit?: () => void;
  onAgain?: () => void;
};

/** What can be done with one message of the chat. */
export function TurnActions({ of, text, spoken, onEdit, onAgain }: TurnActionsProps) {
  const { store } = useApp();
  const voice = useSetting("voice.on").value === "on";
  const reads = useSetting("voice.read").value === "on" && voice;
  const [copied, setCopied] = useState(false);
  const [shares, setShares] = useState(false);
  useEffect(() => {
    let current = true;
    store.core.canShare().then(
      (can) => current && setShares(can),
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, [store]);
  useEffect(() => {
    if (!copied) return undefined;
    const timer = setTimeout(() => setCopied(false), COPIED_MS);
    return () => clearTimeout(timer);
  }, [copied]);
  const copy = () =>
    navigator.clipboard.writeText(text).then(
      () => setCopied(true),
      () => store.notify("error", "The text could not be copied."),
    );
  return (
    <div className="turn-actions" data-of={of} aria-label={of === "request" ? "Your message" : "This answer"}>
      <Action icon={copied ? Check : Copy} name={copied ? "Copied" : "Copy"} onClick={() => void copy()} />
      {shares && <Action icon={Share2} name="Share" onClick={() => void store.attempt(() => store.core.shareText(text))} />}
      {of === "request" && <SaveQuestion question={text} />}
      {onEdit && <Action icon={Pencil} name="Edit" onClick={onEdit} />}
      {of === "answer" && reads && <Action icon={Volume2} name="Read aloud" onClick={() => void store.attempt(() => store.core.readAloud(spoken ?? spokenText(text)))} />}
      {onAgain && <Action icon={RotateCcw} name="Ask again" onClick={onAgain} />}
    </div>
  );
}

function Action({ icon: Icon, name, onClick }: { icon: LucideIcon; name: string; onClick(): void }) {
  return (
    <button type="button" title={name} aria-label={name} onClick={onClick}>
      <Icon className="icon" aria-hidden />
    </button>
  );
}
