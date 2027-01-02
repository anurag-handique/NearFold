import { PanelRightClose, PanelRightOpen, SquarePen, Trash2 } from "lucide-react";
import { useState } from "react";
import { useSetting } from "../../app/context";
import type { Talk } from "./history";

type RecentsProps = { talks: readonly Talk[]; open: number | null; onShow(talk: Talk): void; onRemove(id: number): void; onNew(): void };

/** The column of conversations on the right of every chat. It is closed to begin with. */
export function Recents({ talks, open, onShow, onRemove, onNew }: RecentsProps) {
  const days = useSetting("assistant.history").value;
  const [shut, setShut] = useState(true);
  const toggle = shut ? "Show history" : "Hide history";
  return (
    <nav className="talks" aria-label="History" data-shut={shut || undefined}>
      <div className="talks-head">
        <button type="button" className="composer-icon" title={toggle} aria-label={toggle} onClick={() => setShut(!shut)}>
          {shut ? <PanelRightOpen className="icon" aria-hidden /> : <PanelRightClose className="icon" aria-hidden />}
        </button>
        <button type="button" className="composer-icon" title="New conversation" aria-label="New conversation" onClick={onNew}>
          <SquarePen className="icon" aria-hidden />
        </button>
      </div>
      {!shut && (
        <>
          <span className="small muted">Recents</span>
          {talks.map((talk) => {
            const first = talk.turns[0]?.question ?? "";
            return (
              <div key={talk.id} className="recent" data-open={talk.id === open || undefined}>
                <button type="button" className="recent-talk" aria-current={talk.id === open || undefined} title={first} onClick={() => talk.id !== open && onShow(talk)}>
                  {first}
                </button>
                <button type="button" className="recent-delete" title="Delete conversation" aria-label={`Delete conversation: ${first}`} onClick={() => onRemove(talk.id)}>
                  <Trash2 className="icon" aria-hidden />
                </button>
              </div>
            );
          })}
          {talks.length === 0 && <p className="small muted">{days === "off" ? "Kept until Neofile closes." : `Kept for ${days} days.`}</p>}
        </>
      )}
    </nav>
  );
}
