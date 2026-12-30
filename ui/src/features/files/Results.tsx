import type { FileRow, SortKey } from "../../bridge/types";
import { formatDate, formatSize } from "../../shared/format";

export type Sorting = { sort: SortKey; descending: boolean };

type Props = {
  rows: FileRow[];
  sorting: Sorting;
  onSort: (sort: SortKey) => void;
};

const COLUMNS: { key: SortKey | null; label: string; number?: boolean }[] = [
  { key: "name", label: "Name" },
  { key: null, label: "Folder" },
  { key: "size", label: "Size", number: true },
  { key: "modified", label: "Modified", number: true },
];

/** Only the first part is cut when space is short, because the last folder says the most. */
function FolderPath({ path }: { path: string }) {
  const end = path.search(/[^\\/]+[\\/]?$/);
  return (
    <span className="folder-path">
      <span>{path.slice(0, end)}</span>
      <span>{path.slice(end)}</span>
    </span>
  );
}

export function Results({ rows, sorting, onSort }: Props) {
  return (
    <table>
      <thead>
        <tr>
          {COLUMNS.map(({ key, label, number }) => {
            const active = key !== null && sorting.sort === key;
            const direction = sorting.descending ? "descending" : "ascending";
            return (
              <th
                key={label}
                scope="col"
                className={number ? "number" : undefined}
                aria-sort={active ? direction : undefined}
              >
                {key ? (
                  <button type="button" className="sort" onClick={() => onSort(key)}>
                    {label}
                    {active && <span aria-hidden="true">{sorting.descending ? " ↓" : " ↑"}</span>}
                  </button>
                ) : (
                  label
                )}
              </th>
            );
          })}
        </tr>
      </thead>
      <tbody>
        {rows.map((row) => (
          <tr key={row.id}>
            <td title={row.name}>
              {row.name}
              {row.missing && <span className="note">Not connected</span>}
              {row.cloudOnly && <span className="note">Cloud only</span>}
            </td>
            <td title={row.displayFolder}>
              <FolderPath path={row.displayFolder} />
            </td>
            <td className="number">{formatSize(row.size)}</td>
            <td className="number">{row.modifiedMs === null ? "" : formatDate(row.modifiedMs)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
