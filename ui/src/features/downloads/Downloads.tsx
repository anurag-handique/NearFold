import { Download } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useApp, useAppState } from "../../app/context";
import { Button, Progress } from "../../shared/controls";
import { formatSize } from "../../shared/format";
import { STAGES, percent, running, type Running } from "./running";
import "./downloads.css";

/** At the end of the status bar on every screen while something is downloaded. Pressing it lists all of them. */
export function Downloads() {
  const [first, ...others] = running(useAppState());
  return first ? <Indicator first={first} others={others} /> : null;
}

function Indicator({ first, others }: { first: Running; others: readonly Running[] }) {
  const [open, setOpen] = useState(false);
  const place = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!open) return;
    const away = (event: PointerEvent) => {
      if (event.target instanceof Node && !place.current?.contains(event.target)) setOpen(false);
    };
    const escape = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      // Otherwise it would also clear the search.
      event.stopPropagation();
      setOpen(false);
      button.current?.focus();
    };
    document.addEventListener("pointerdown", away);
    document.addEventListener("keydown", escape, true);
    return () => {
      document.removeEventListener("pointerdown", away);
      document.removeEventListener("keydown", escape, true);
    };
  }, [open]);

  const more = others.length;
  const title = `${STAGES[first.stage]} ${first.file}`;
  return (
    <div className="downloads" ref={place}>
      <button
        ref={button}
        type="button"
        className="downloads-button"
        aria-expanded={open}
        title={more > 0 ? `${title}, and ${more} more` : title}
        onClick={() => setOpen(!open)}
      >
        <Download className="icon" aria-hidden />
        <span className="cut">{first.file}</span>
        <span aria-hidden>
          <Progress label={title} paused={first.stage === "waiting"} share={first.done / first.total} />
        </span>
        <span className="downloads-percent">{`${percent(first)}%`}</span>
        {more > 0 && <span>{`+${more}`}</span>}
      </button>
      {open && (
        <section className="downloads-list" aria-label="Downloads">
          <h2>Downloads</h2>
          <ul>
            {[first, ...others].map((each) => (
              <Item key={`${each.kind} ${each.id}`} item={each} />
            ))}
          </ul>
        </section>
      )}
    </div>
  );
}

function Item({ item }: { item: Running }) {
  const { store } = useApp();
  const { kind, id, name, file, stage, done, total } = item;
  const stop = () => void (kind === "ai" ? store.cancelAddingModel(id) : store.cancelVoiceDownload(id));
  return (
    <li>
      <div>
        <div>{name}</div>
        <p className="small muted path">{file}</p>
      </div>
      <Button small aria-label={`${stage === "downloading" ? "Pause" : "Cancel"} ${file}`} onClick={stop}>
        {stage === "downloading" ? "Pause" : "Cancel"}
      </Button>
      <Progress label={`${STAGES[stage]} ${name}`} paused={stage === "waiting"} share={done / total} />
      <p className="small muted">
        {stage === "waiting" ? STAGES.waiting : `${STAGES[stage]}, ${formatSize(done)} of ${formatSize(total)}, ${percent(item)}%`}
      </p>
    </li>
  );
}
