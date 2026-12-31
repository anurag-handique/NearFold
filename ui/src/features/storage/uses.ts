import type { StorageSummary } from "../../bridge/types";
import { FILE_TYPES, fileTypeId } from "../../shared/file-types";
import { lastPart, lastTwoParts } from "../../shared/paths";

export type Use = { key: string; label: string; title?: string | undefined; note?: string | undefined; bytes: number; files: number };

const FOLDERS_SHOWN = 8;

/** Adds up the extensions of each type. A type comes from the file names here, not from the contents. */
export function byType({ byExtension }: StorageSummary): Use[] {
  const uses = new Map<string, Use>();
  for (const { extension, files, bytes } of byExtension) {
    const id = fileTypeId(extension) ?? "other";
    const label = FILE_TYPES.find((type) => type.id === id)?.label ?? "Other";
    const use = uses.get(id) ?? { key: id, label, bytes: 0, files: 0 };
    uses.set(id, { ...use, bytes: use.bytes + bytes, files: use.files + files });
  }
  return [...uses.values()].toSorted((a, b) => b.bytes - a.bytes);
}

/** The largest folders, then everything else as one line, so that the lines add up to the total. */
export function byFolder({ byFolder: folders, bytes, files }: StorageSummary): Use[] {
  const shown = folders.slice(0, FOLDERS_SHOWN).map(({ displayPath, loose, ...use }) => ({
    ...use,
    key: `${displayPath}${loose ? " files" : ""}`,
    label: loose ? `Files directly in ${lastPart(displayPath)}` : lastTwoParts(displayPath),
    title: displayPath,
  }));
  const rest = {
    key: "rest",
    label: "Everything else",
    bytes: shown.reduce((left, use) => left - use.bytes, bytes),
    files: shown.reduce((left, use) => left - use.files, files),
  };
  return rest.files > 0 ? [...shown, rest] : shown;
}
