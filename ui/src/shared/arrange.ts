/** A person's order of things and what is hidden, such as "files overview -storage". "usual" when nothing was changed. */
export const USUAL = "usual";

export type Arranged<Id extends string> = { id: Id; shown: boolean };

/** What the text does not name, such as something a newer version added, keeps its place after what stood before it. */
export function readOrder<Id extends string>(value: string, usual: readonly Id[]): Arranged<Id>[] {
  if (value === USUAL) return usual.map((id) => ({ id, shown: true }));
  const list: Arranged<Id>[] = [];
  for (const part of value.split(" ")) {
    const name = part.replace(/^-/, "");
    const id = usual.find((each) => each === name);
    if (id && !list.some((each) => each.id === id)) list.push({ id, shown: !part.startsWith("-") });
  }
  usual.forEach((id, at) => {
    if (list.some((each) => each.id === id)) return;
    const before = list.findIndex((each) => each.id === usual[at - 1]);
    list.splice(before + 1, 0, { id, shown: true });
  });
  return list;
}

export function writeOrder<Id extends string>(list: readonly Arranged<Id>[], usual: readonly Id[]): string {
  const same = list.length === usual.length && list.every(({ id, shown }, at) => shown && id === usual[at]);
  return same ? USUAL : list.map(({ id, shown }) => (shown ? id : `-${id}`)).join(" ");
}

export const shownOf = <Id extends string>(value: string, usual: readonly Id[]): Id[] =>
  readOrder(value, usual)
    .filter(({ shown }) => shown)
    .map(({ id }) => id);

export const RAIL_ITEMS = ["overview", "files", "ask", "storage", "organise", "activity", "privacy", "collections", "knowledge"] as const;
export const TOOLBAR_ITEMS = ["scan", "rail", "pane", "actions", "theme", "alerts"] as const;
export const OVERVIEW_PARTS = ["space", "ask", "pies", "dates", "suggested", "recent"] as const;
