import { useApp } from "../../app/context";
import type { FileRow } from "../../bridge/types";
import { Button } from "../../shared/controls";
import { FileIcon } from "../../shared/file-types";

/** A file with the line of it that something comes from. */
export function Source({ file, line }: { file: FileRow; line: string | null }) {
  const { store } = useApp();
  return (
    <div className="knowledge-source">
      <span className="cell-name" title={file.displayFolder}>
        <FileIcon extension={file.extension} />
        <span className="cut">{file.name}</span>
      </span>
      <Button look="link" aria-label={`Show ${file.name} in folder`} onClick={() => void store.attempt(() => store.core.revealFile(file.id))}>
        Show in folder
      </Button>
      {line !== null && <p className="small muted knowledge-line">{line}</p>}
    </div>
  );
}

/** `2026-04-03`, `2026-04` or `--04-03` as words. */
export function dayText(day: string): string {
  const [, year, month, date] = /^(\d{4}|-)-(\d\d)(?:-(\d\d))?$/.exec(day) ?? [];
  if (!month) return day;
  const at = Date.UTC(Number(year === "-" ? 2000 : year), Number(month) - 1, Number(date ?? 1), 12);
  return new Intl.DateTimeFormat("en-GB", {
    day: date ? "numeric" : undefined,
    month: "long",
    year: year === "-" ? undefined : "numeric",
    timeZone: "UTC",
  }).format(at);
}
