/** One line of a text that the app itself wrote: words, or a step of a numbered list with a short title. */
export type Line = { from: number; text: string; item: { number: number; title: string; rest: string } | null };

const ITEM = /^(\d+)\. ([^:]{1,40}): (.+)$/;

export function linesOf(text: string): Line[] {
  let from = 0;
  return text.split("\n").map((line) => {
    const [, number, title, rest] = ITEM.exec(line) ?? [];
    const own = { from, text: line, item: number && title && rest ? { number: Number(number), title, rest } : null };
    from += line.length + 1;
    return own;
  });
}

/** The same text for the ear, which needs no numbers. */
export function spokenText(text: string): string {
  return linesOf(text)
    .map(({ text: line, item }) => (item ? `${item.title}: ${item.rest}.` : line))
    .join("\n");
}
