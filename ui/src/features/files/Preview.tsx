/* oxlint-disable jsx-a11y/prefer-tag-over-role */
import { ChevronDown, ChevronUp, WrapText } from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { useApp, useSetting } from "../../app/context";
import type { TextPage } from "../../bridge/types";
import { Button } from "../../shared/controls";
import { CodeText, codeOf } from "./CodeText";
import { languageOf } from "./code-language";
import { MarkedText } from "./MarkedText";
import { placeName } from "./places";

type PreviewProps = {
  fileId: number;
  /** Says what a code file is written in. */
  fileName: string;
  /** The search text to mark. */
  text: string;
  /** Where to start. The document's beginning without it. */
  passageId: number | undefined;
  partial: boolean;
};

/** How much of the box one press moves, so that the last lines stay in sight. */
const STEP = 0.85;
/** Longer lines than this are broken at the edge from the start, as in a file that is all on one line. */
const LONG_LINE = 240;

/** The text of a document as it was last read. The file itself is not opened. */
export function Preview({ fileId, fileName, text, passageId, partial }: PreviewProps) {
  const { store } = useApp();
  const [page, setPage] = useState<(TextPage & { backwards: boolean }) | null>(null);
  const [start, setStart] = useState<{ at: number | undefined; backwards: boolean }>({ at: passageId, backwards: false });
  const box = useRef<HTMLDivElement>(null);
  /** Whether the part that is shown has more above or below what fits the box. */
  const [wrapped, setWrapped] = useState<boolean | null>(null);
  const [hidden, setHidden] = useState({ above: false, below: false });
  const measure = useCallback(() => {
    if (!box.current) return;
    const { scrollTop, scrollHeight, clientHeight } = box.current;
    const above = scrollTop > 1;
    const below = scrollHeight - clientHeight - scrollTop > 1;
    setHidden((old) => (old.above === above && old.below === below ? old : { above, below }));
  }, []);

  useEffect(() => {
    let current = true;
    store.core.readText(fileId, text, start.at, start.backwards).then(
      (answer) => {
        if (current) setPage({ ...answer, backwards: start.backwards });
      },
      () => current && setPage(null),
    );
    return () => {
      current = false;
    };
  }, [store, fileId, text, start]);

  useLayoutEffect(() => {
    const element = box.current;
    if (!element || !page) return;
    // Going back, the person reads on from the end.
    element.scrollTop = page.backwards ? element.scrollHeight : 0;
    measure();
    const size = new ResizeObserver(measure);
    size.observe(element);
    return () => size.disconnect();
  }, [page, measure]);

  const size = Number(useSetting("preview.textSize").value) / 100;
  const tab = useSetting("code.tabWidth").value;
  const code = useMemo(() => {
    const items = page?.items ?? [];
    // Only text that is counted in lines, and not a document inside a ZIP file.
    if (items.length === 0 || items.some(({ place }) => place.kind !== "lines" || place.inside !== null)) return null;
    const language = languageOf(fileName, items[0]?.text.map((part) => part.text).join("") ?? "");
    return language ? { language, ...codeOf(items, Number(tab)) } : null;
  }, [page, fileName, tab]);
  const wrapping = useSetting("code.wrap").value;
  const wrap = wrapped ?? (code !== null && (wrapping === "on" || (wrapping === "auto" && code.longest > LONG_LINE)));

  /** False when this part has no more that way. Asks the box itself: what was measured last can be a moment old. */
  const scroll = (direction: 1 | -1): boolean => {
    const element = box.current;
    if (!element) return false;
    const before = element.scrollTop;
    const end = Math.max(0, element.scrollHeight - element.clientHeight);
    const next = Math.min(end, Math.max(0, before + direction * element.clientHeight * STEP));
    if (Math.abs(next - before) <= 1) return false;
    element.scrollTop = next;
    measure();
    return true;
  };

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
  const earlier = hidden.above || page.hasEarlier;
  const later = hidden.below || page.hasLater;
  return (
    <section className="preview" aria-labelledby="preview">
      <header>
        <h3 id="preview">{code ? code.language.name : "Text"}</h3>
        {code && <Button look="icon" icon={WrapText} aria-label="Wrap long lines" title="Wrap long lines" aria-pressed={wrap} onClick={() => setWrapped(!wrap)} />}
        {/* They move through this part first, then on to the next. */}
        <Button
          look="icon"
          icon={ChevronUp}
          aria-label="Earlier text"
          title={earlier ? "Earlier text" : later ? "This is the start of the text" : "All of the text is shown"}
          disabled={!earlier}
          onClick={() => {
            if (!scroll(-1) && page.hasEarlier) setStart({ at: first.id, backwards: true });
          }}
        />
        <Button
          look="icon"
          icon={ChevronDown}
          aria-label="Later text"
          title={later ? "Later text" : earlier ? "This is the end of the text" : "All of the text is shown"}
          disabled={!later}
          onClick={() => {
            if (!scroll(1) && page.hasLater) setStart({ at: last.id + 1, backwards: false });
          }}
        />
      </header>
      {/* It scrolls, so the keyboard has to reach it. */}
      <div
        ref={box}
        className={`reading preview-text${code ? " code" : ""}`}
        data-wrap={(code && wrap) || undefined}
        style={{ ...(size !== 1 && { "--preview-size": size }), ...(code && { "--code-longest": `${code.longest}ch`, "--code-digits": `${String(code.parts.at(-1)?.lines.at(-1)?.number ?? 1).length}ch` }) } as CSSProperties}
        role="group"
        aria-label={code ? "Code of the file" : "Text of the document"}
        // oxlint-disable-next-line jsx-a11y/no-noninteractive-tabindex
        tabIndex={0}
        onScroll={measure}
      >
        {code && <CodeText code={code} language={code.language} />}
        {!code && page.items.map((passage, index) => {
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
        {partial ? "Text only, and some of it is missing. " : !spoken && !code && "Text only, without layout or pictures. "}
        {spoken ? "Open the file to hear it." : code ? "As it was when it was last read." : "Open the file to see all of it."}
      </p>
    </section>
  );
}
