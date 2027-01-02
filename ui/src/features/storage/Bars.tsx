import { formatCount, formatSize } from "../../shared/format";
import type { Use } from "./uses";

/** A list with a bar for each line. The numbers say everything; the bars only make it quicker to see. */
export function Bars({ uses, colors }: { uses: readonly Use[]; colors?: ReadonlyMap<string, string> }) {
  const most = Math.max(1, ...uses.map((use) => use.bytes));
  return (
    <ul className="bars">
      {uses.map((use) => (
        <li key={use.key} title={use.title}>
          <span className="bar-name">
            {use.icon && <use.icon className="icon" style={{ color: colors?.get(use.key) }} aria-hidden />}
            <span className="cut">{use.label}</span>
          </span>
          <span className="bar" aria-hidden>
            <i
              style={{
                width: `${(use.bytes / most) * 100}%`,
                background: colors?.get(use.key),
              }}
            />
          </span>
          <span className="end">{formatSize(use.bytes)}</span>
          <span className="end small muted">{use.note ?? formatCount(use.files, "file")}</span>
        </li>
      ))}
    </ul>
  );
}
