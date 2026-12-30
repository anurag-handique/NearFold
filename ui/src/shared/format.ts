const number = new Intl.NumberFormat();
const date = new Intl.DateTimeFormat(undefined, { dateStyle: "medium" });
const dateTime = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

export const formatDate = (ms: number) => date.format(ms);
export const formatDateTime = (ms: number) => dateTime.format(ms);

export function count(value: number, one: string, many = `${one}s`): string {
  return `${number.format(value)} ${value === 1 ? one : many}`;
}

/** Counts in steps of 1,024, as File Explorer does. */
export function formatSize(bytes: number): string {
  if (bytes < 1024) return count(bytes, "byte");
  let size = bytes / 1024;
  let unit = "KB";
  for (const next of ["MB", "GB", "TB"]) {
    if (size < 1000) break;
    size /= 1024;
    unit = next;
  }
  return `${size < 10 ? size.toFixed(1) : number.format(Math.round(size))} ${unit}`;
}

/** Shortens a path in the middle, so that both the drive and the last folder stay readable. */
export function shortenPath(path: string, length: number): string {
  if (path.length <= length) return path;
  const start = Math.floor((length - 1) / 3);
  return `${path.slice(0, start)}…${path.slice(start + 1 - length)}`;
}

const REASONS: Record<string, string> = {
  permission_denied: "Windows did not allow Nearfold to look inside",
  not_found: "It disappeared during the scan",
  in_use: "Another program was using it",
  cloud_only: "Its contents are only in the cloud, so it was not downloaded",
  link_skipped: "It is a link to another place, and links are not followed",
  root_unavailable: "The folder or its drive is not connected",
  root_replaced: "A different drive or folder is now in its place",
};

export const reasonText = (reason: string) => REASONS[reason] ?? "It could not be read";
