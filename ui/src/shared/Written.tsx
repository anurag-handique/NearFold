import { linesOf, type Line } from "./lists";
import { useTyping } from "./Typed";

/** A text that the app itself wrote. Its numbered lines are shown as a list, with their titles in bold. */
export function Written({ text, live = false }: { text: string; live?: boolean }) {
  const shown = useTyping(text, live);
  const groups: Line[][] = [];
  for (const line of linesOf(text)) {
    if (line.from > 0 && shown <= line.from) break;
    const last = groups.at(-1);
    if (last && Boolean(last[0]?.item) === Boolean(line.item)) last.push(line);
    else groups.push([line]);
  }
  return (
    <div className="answer written">
      {groups.map((lines) => {
        const first = lines[0]!;
        if (!first.item) return <p key={first.from}>{lines.map((line) => line.text.slice(0, shown - line.from)).join("\n")}</p>;
        return (
          <ol key={first.from} start={first.item.number}>
            {lines.map(({ from, item }) => {
              const { number, title, rest } = item!;
              const before = from + `${number}. `.length;
              return (
                <li key={from}>
                  <strong>{`${title}:`.slice(0, Math.max(0, shown - before))}</strong> {rest.slice(0, Math.max(0, shown - before - title.length - 2))}
                </li>
              );
            })}
          </ol>
        );
      })}
    </div>
  );
}
