export type Part = { text: string; match: boolean; start: number };

/** Splits `text` where any of the typed words match, ignoring case. */
export function highlight(text: string, search: string): Part[] {
  const words = search.split(/\s+/).filter(Boolean);
  if (words.length === 0) return [{ text, match: false, start: 0 }];
  // The longest first, so "invoices" wins over "invoice".
  const pattern = words
    .toSorted((a, b) => b.length - a.length)
    .map((word) => word.replace(/[\\^$.*+?()[\]{}|/]/g, String.raw`\$&`))
    .join("|");
  const parts: Part[] = [];
  let start = 0;
  for (const [index, part] of text.split(new RegExp(`(${pattern})`, "giu")).entries()) {
    if (part !== "") parts.push({ text: part, match: index % 2 === 1, start });
    start += part.length;
  }
  return parts;
}
