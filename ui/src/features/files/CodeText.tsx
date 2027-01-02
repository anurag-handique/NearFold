import { memo, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type { TextPage } from "../../bridge/types";
import { wordsOf, type Language, type Word } from "./code-language";

/** As in CSS, so that the room for a part is known before it is drawn. */
const LINE_REM = 1.25;
/** More blank lines than this between two parts mean that something else is missing. */
const MOST_BLANK = 500;
const TAB = 4;

type Hit = { start: number; end: number };
type Part = { id: number; start: number; end: number; lines: { start: number; end: number; number: number | null }[] };
export type Code = { text: string; hits: Hit[]; parts: Part[]; longest: number };

/** Puts the parts of a page together again, each line with its number in the file. */
export function codeOf(items: TextPage["items"], tab = TAB): Code {
  let text = "";
  let longest = 0;
  const hits: Hit[] = [];
  const parts: Part[] = [];
  let next: number | null = null;
  for (const { id, place, text: pieces } of items) {
    const first = place.number ?? next ?? 1;
    const before = parts.at(-1);
    // The core leaves out blank lines at the end of a part. The numbers say how many.
    const blank = next === null ? 0 : first - next;
    if (before && blank > 0 && blank <= MOST_BLANK) {
      for (let line = 0; line < blank; line++) before.lines.push({ start: before.end, end: before.end, number: first - blank + line });
    }
    const start = text.length;
    for (const piece of pieces) {
      if (piece.hit) hits.push({ start: text.length, end: text.length + piece.text.length });
      text += piece.text;
    }
    const lines: Part["lines"] = [];
    let at = start;
    let number = first;
    for (const line of text.slice(start).split("\n")) {
      // A very long line comes in several parts, and only the first of them has its number.
      lines.push({ start: at, end: at + line.length, number: next !== null && number < next ? null : number });
      longest = Math.max(longest, line.length + (line.split("\t").length - 1) * (tab - 1));
      at += line.length + 1;
      number += 1;
    }
    next = Math.max(next ?? 0, number);
    parts.push({ id, start, end: text.length, lines });
    text += "\n";
  }
  return { text, hits, parts, longest };
}

/** One line: its words in their colours, and what was searched for marked over them. */
function painted(text: string, start: number, end: number, words: readonly Word[], hits: readonly Hit[]): ReactNode {
  const own = words.filter((word) => word.end > start && word.start < end);
  const found = hits.filter((hit) => hit.end > start && hit.start < end);
  if (own.length === 0 && found.length === 0) return text.slice(start, end);
  const edges = [start, end, ...own.flatMap((word) => [word.start, word.end]), ...found.flatMap((hit) => [hit.start, hit.end])];
  const cuts = [...new Set(edges.filter((edge) => edge >= start && edge <= end))].toSorted((a, b) => a - b);
  return cuts.slice(1).map((to, index) => {
    const from = cuts[index] ?? start;
    const tone = own.find((word) => word.start <= from && word.end >= to)?.tone;
    const piece = text.slice(from, to);
    const Tag = found.some((hit) => hit.start <= from && hit.end >= to) ? "mark" : "span";
    return tone || Tag === "mark" ? (
      <Tag key={from} className={tone && (tone === "number" ? "code-number-word" : `code-${tone}`)}>
        {piece}
      </Tag>
    ) : (
      piece
    );
  });
}

/** Drawn without colours until it comes near, so that a file of thousands of lines opens at once. */
const CodePart = memo(function CodePart({ code, part, words }: { code: Code; part: Part; words: readonly Word[] }) {
  const ref = useRef<HTMLDivElement>(null);
  const [near, setNear] = useState(typeof IntersectionObserver === "undefined");
  useEffect(() => {
    const element = ref.current;
    if (near || !element) return;
    const seen = new IntersectionObserver((entries) => entries.some((entry) => entry.isIntersecting) && setNear(true), { rootMargin: "600px" });
    seen.observe(element);
    return () => seen.disconnect();
  }, [near]);
  const own = near ? words.filter((word) => word.end > part.start && word.start < part.end) : [];
  const hits = code.hits.filter((hit) => hit.end > part.start && hit.start < part.end);
  return (
    <div ref={ref} className="code-part" style={{ containIntrinsicBlockSize: `auto ${part.lines.length * LINE_REM}rem` }}>
      {part.lines.map(({ start, end, number }, index) => (
        // The lines of a part never change their order.
        // oxlint-disable-next-line react/no-array-index-key
        <div key={index} className="code-line">
          <span className="code-number" aria-hidden>
            {number}
          </span>
          <code>{painted(code.text, start, end, own, hits)}</code>
        </div>
      ))}
    </div>
  );
});

/** The text of a code file as an editor shows it. It is never treated as anything but text. */
export function CodeText({ code, language }: { code: Code; language: Language }) {
  const words = useMemo(() => wordsOf(code.text, language), [code, language]);
  return code.parts.map((part) => <CodePart key={part.id} code={code} part={part} words={words} />);
}
