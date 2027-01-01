/* oxlint-disable jsx-a11y/prefer-tag-over-role */
import { ChevronDown, ChevronUp } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useApp } from "../../app/context";
import type { TextPage } from "../../bridge/types";
import { Button } from "../../shared/controls";
import { MarkedText } from "./MarkedText";
import { placeName } from "./places";

type PreviewProps = {
  fileId: number;
  /** The search text to mark. */
  text: string;
  /** Where to start. The document's beginning without it. */
  passageId: number | undefined;
  partial: boolean;
};

/** The text of a document as it was last read. The file itself is not opened. */
export function Preview({ fileId, text, passageId, partial }: PreviewProps) {
  const { store } = useApp();
  const [page, setPage] = useState<TextPage | null>(null);
  const [start, setStart] = useState<{ at: number | undefined; backwards: boolean }>({ at: passageId, backwards: false });
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let current = true;
    store.core.readText(fileId, text, start.at, start.backwards).then(
      (answer) => {
        if (!current) return;
        setPage(answer);
        // Going back, the person reads on from the end.
        if (box.current) box.current.scrollTop = 0;
      },
      () => current && setPage(null),
    );
    return () => {
      current = false;
    };
  }, [store, fileId, text, start]);

  const first = page?.items[0];
  const last = page?.items.at(-1);
  const spoken = page?.items.some((passage) => passage.place.kind === "time") ?? false;
  if (!page) return null;
  if (!first || !last) {
    return (
      <section className="preview" aria-labelledby="preview">
        <h3 id="preview">Text</h3>
        <p className="small muted">No text was found in this file. Pictures and scanned pages are not read yet.</p>
      </section>
    );
  }
  return (
    <section className="preview" aria-labelledby="preview">
      <header>
        <h3 id="preview">Text</h3>
        <Button
          look="icon"
          icon={ChevronUp}
          aria-label="Earlier text"
          disabled={!page.hasEarlier}
          onClick={() => setStart({ at: first.id, backwards: true })}
        />
        <Button
          look="icon"
          icon={ChevronDown}
          aria-label="Later text"
          disabled={!page.hasLater}
          onClick={() => setStart({ at: last.id + 1, backwards: false })}
        />
      </header>
      {/* It scrolls, so the keyboard has to reach it. */}
      {/* oxlint-disable-next-line jsx-a11y/no-noninteractive-tabindex */}
      <div ref={box} className="preview-text" role="group" aria-label="Text of the document" tabIndex={0}>
        {page.items.map((passage, index) => {
          const name = placeName(passage.place);
          const before = page.items[index - 1];
          return (
            <div key={passage.id}>
              {(!before || placeName(before.place) !== name) && <h4>{name}</h4>}
              <p>
                <MarkedText parts={passage.text} />
              </p>
            </div>
          );
        })}
      </div>
      <p className="small muted">
        {spoken && "Written down on this PC from the sound. It can contain mistakes. "}
        {partial ? "Text only, and some of it is missing. " : !spoken && "Text only, without layout or pictures. "}
        {spoken ? "Open the file to hear it." : "Open the file to see all of it."}
      </p>
    </section>
  );
}
