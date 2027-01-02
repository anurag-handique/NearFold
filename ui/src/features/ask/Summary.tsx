import { useEffect } from "react";
import type { AiOutcome, FileRow } from "../../bridge/types";
import { Button, Panel } from "../../shared/controls";
import { Dialog } from "../../shared/Dialog";
import { formatCount } from "../../shared/format";
import { placeName } from "../files/places";
import { Place } from "./Ask";
import { useWork } from "./use-work";
import { Working } from "./Working";

type Summary = Extract<AiOutcome, { kind: "summary" }>;

/** Key points, each with the sentence it comes from. */
export function SummaryView({ summary, model }: { summary: Summary; model: string }) {
  const { points, sources, read, total, more, heldBack } = summary;
  if (points.length === 0) {
    return <p>The model wrote nothing that this text clearly supports, so there is no summary.</p>;
  }
  return (
    <section className="ask-result" aria-label="Summary">
      <h2>{summary.title}</h2>
      {(read < total || more) && (
        <p className="band">{`This covers only a part: ${read} of ${more ? "more than " : ""}${formatCount(total, "part")} of the text.`}</p>
      )}
      <ol className="answer summary-points">
        {points.map((point) => (
          <li key={point.text}>
            {point.text} <span className="small muted">{`[${point.source}]`}</span>
          </li>
        ))}
      </ol>
      <h3>From your documents</h3>
      <Panel>
        {sources.map((source) => (
          <Place key={source.number} number={source.number} file={source.file} place={placeName(source.place)}>
            <blockquote>{source.quote}</blockquote>
          </Place>
        ))}
      </Panel>
      <p className="small muted">
        {heldBack > 0 && `${formatCount(heldBack, "point")} left out, because the text did not clearly support them. `}
        {`Written by ${model} on this PC. It can still be wrong or leave out something important.`}
      </p>
    </section>
  );
}

export function SummaryDialog({ file, onClose }: { file: FileRow; onClose(): void }) {
  const { work, problem, start } = useWork();
  useEffect(() => void start({ kind: "summariseFiles", fileIds: [file.id] }), [start, file.id]);
  return (
    <Dialog wide title={`Summary of ${file.name}`} onClose={onClose}>
      <Working work={work} problem={problem} onStop={onClose} />
      {work?.result?.kind === "summary" && <SummaryView summary={work.result} model={work.model} />}
      <div className="dialog-footer">
        <Button look="main" onClick={onClose}>
          Close
        </Button>
      </div>
    </Dialog>
  );
}
