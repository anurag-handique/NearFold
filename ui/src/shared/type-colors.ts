/** The chart colour each file type has wherever it is drawn. The tokens are in tokens.css. */
const OWN: Readonly<Record<string, number>> = { archive: 1, image: 2, pdf: 3, video: 4, other: 5, code: 6, audio: 7 };
const SLOTS = 7;

/**
 * Colours for the types of one chart, given largest first. A type with a colour of its own always gets it.
 * The others take what is free, and beyond the last colour they are grey. No two share a colour.
 */
export function typeColors(ids: readonly string[]): Map<string, string> {
  const taken = new Set(ids.map((id) => OWN[id]).filter((slot) => slot !== undefined));
  const free = Array.from({ length: SLOTS }, (_, at) => at + 1).filter((slot) => !taken.has(slot));
  return new Map(
    ids.map((id) => {
      const slot = id === "rest" ? undefined : (OWN[id] ?? free.shift());
      return [id, `var(--chart-${slot ?? "rest"})`];
    }),
  );
}
