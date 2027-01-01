import { useCallback } from "react";
import { useApp } from "../../app/context";
import type { Core } from "../../bridge/core";
import type { FactValue } from "../../bridge/documents";
import type { FileRow } from "../../bridge/types";
import { Button } from "../../shared/controls";
import { Dialog } from "../../shared/Dialog";
import { useAnswer } from "../use-answer";
import { dayText, Source } from "./shared";
import "./knowledge.css";

/** The dates, amounts and organisations of one document, each with its line, and related files. */
export function Facts({ file, onClose }: { file: FileRow; onClose(): void }) {
  const { openGraph } = useApp();
  const ask = useCallback((core: Core) => core.getFileFacts(file.id), [file.id]);
  const { answer, problem } = useAnswer(ask);
  const empty = answer && answer.dates.length + answer.amounts.length + answer.organisations.length + answer.related.length === 0;
  return (
    <Dialog wide title={`Names and dates in ${file.name}`} onClose={onClose}>
      <div className="knowledge-facts">
        {problem && <p className="problem">{problem}</p>}
        {!answer && !problem && <p className="muted">Reading…</p>}
        {empty && <p>None found. Only documents whose text Nearfold has read are looked at.</p>}
        {answer && (
          <>
            {!empty && (
              <Button small onClick={() => openGraph({ kind: "file", fileId: file.id })}>
                Show in the graph
              </Button>
            )}
            <Values title="Dates" values={answer.dates} show={dayText} />
            <Values title="Amounts" values={answer.amounts} />
            <Values title="Organisations" values={answer.organisations} />
            {answer.related.length > 0 && (
              <section>
                <h3>Related files</h3>
                {answer.related.map((other) => (
                  <Source key={other.file.id} file={other.file} line={`Both name ${other.because.join(", ")}`} />
                ))}
              </section>
            )}
          </>
        )}
      </div>
      <div className="dialog-footer">
        <Button look="main" onClick={onClose}>
          Close
        </Button>
      </div>
    </Dialog>
  );
}

function Values({ title, values, show = (value) => value }: { title: string; values: FactValue[]; show?(value: string): string }) {
  if (values.length === 0) return null;
  return (
    <section>
      <h3>{title}</h3>
      <ul className="knowledge-list">
        {values.map((value) => (
          <li key={value.readings.join("/")}>
            {value.readings.length > 1 ? `Unclear: ${value.readings.map(show).join(" or ")}` : show(value.readings[0] ?? "")}
            <p className="small muted knowledge-line">{value.line}</p>
          </li>
        ))}
      </ul>
    </section>
  );
}
