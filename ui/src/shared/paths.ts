/** The paths here are display text from the core. They are never sent back to it. */
export function joinPath(folder: string, inside: string): string {
  const separator = folder.includes("\\") ? "\\" : "/";
  return folder.replace(/[\\/]+$/, "") + separator + inside.replaceAll("/", separator);
}

export function lastPart(path: string): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts.at(-1) ?? path;
}

/** `Documents\Projects`, so that folders with the same name can be told apart. */
export function lastTwoParts(path: string): string {
  const [start, end] = splitEnd(path);
  return start ? lastPart(start) + end : path;
}

/** Drops what comes before the chosen folder: `D:\Work\Docs\2025` in `D:\Work\Docs` is `Docs\2025`. */
export function withinRoot(folder: string, roots: readonly string[]): string {
  for (const root of roots) {
    const trimmed = root.replace(/[\\/]+$/, "");
    if (folder === root || folder === trimmed) return lastPart(root);
    const rest = folder.slice(trimmed.length);
    if (folder.startsWith(trimmed) && /^[\\/]/.test(rest)) return lastPart(root) + rest;
  }
  return folder;
}

/** Everything before the last part, and the last part with its separator. */
export function splitEnd(path: string): [start: string, end: string] {
  const at = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
  return at <= 0 ? ["", path] : [path.slice(0, at), path.slice(at)];
}

/** Cut after each separator, so a long path can wrap between folders and not inside a name. */
export function pathParts(path: string): { text: string; start: number }[] {
  return [...path.matchAll(/[^\\/]*[\\/]*/g)]
    .filter(([text]) => text !== "")
    .map((match) => ({ text: match[0], start: match.index }));
}
