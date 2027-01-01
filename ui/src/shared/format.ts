export type Formats = "system" | "fixed";

const whole = new Intl.NumberFormat();
const oneDecimal = new Intl.NumberFormat(undefined, {
  minimumFractionDigits: 1,
  maximumFractionDigits: 1,
});

export function formatNumber(value: number): string {
  return whole.format(value);
}

export function formatCount(count: number, one: string, many = `${one}s`): string {
  return `${whole.format(count)} ${count === 1 ? one : many}`;
}

/** 1 KB is 1,024 bytes, as in Windows. */
export function formatSize(bytes: number): string {
  if (bytes < 1024) return formatCount(bytes, "byte");
  const units = ["KB", "MB", "GB", "TB"];
  let value = bytes / 1024;
  let unit = 0;
  // 1,023.95 would be shown as 1,024.0, so it moves up a unit.
  while (value >= 1023.95 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${unit === 0 ? whole.format(Math.round(value)) : oneDecimal.format(value)} ${units[unit]}`;
}

const dateFormats = {
  system: new Intl.DateTimeFormat(undefined, { dateStyle: "medium" }),
  fixed: new Intl.DateTimeFormat("en-GB", { day: "2-digit", month: "short", year: "numeric" }),
};
const timeFormats = {
  system: new Intl.DateTimeFormat(undefined, { timeStyle: "short" }),
  fixed: new Intl.DateTimeFormat("en-GB", { hour: "2-digit", minute: "2-digit" }),
};

export function formatDate(ms: number | null, formats: Formats): string {
  return ms === null ? "Not known" : dateFormats[formats].format(ms);
}

const monthFormats = {
  system: new Intl.DateTimeFormat(undefined, { month: "short", year: "numeric", timeZone: "UTC" }),
  fixed: new Intl.DateTimeFormat("en-GB", { month: "short", year: "numeric", timeZone: "UTC" }),
};

/** `month` starts at 1. */
export function formatMonth(year: number, month: number, formats: Formats): string {
  return monthFormats[formats].format(Date.UTC(year, month - 1));
}

const shortMonths = {
  system: new Intl.DateTimeFormat(undefined, { month: "short", timeZone: "UTC" }),
  fixed: new Intl.DateTimeFormat("en-GB", { month: "short", timeZone: "UTC" }),
};

/** For an axis. `month` starts at 1. */
export function formatShortMonth(month: number, formats: Formats): string {
  return shortMonths[formats].format(Date.UTC(2024, month - 1));
}

const dayFormats = {
  system: new Intl.DateTimeFormat(undefined, { day: "numeric", month: "short" }),
  fixed: new Intl.DateTimeFormat("en-GB", { day: "numeric", month: "short" }),
};

/** "3 Dec". */
export function formatDay(ms: number, formats: Formats): string {
  return dayFormats[formats].format(ms);
}

/** A change, with its sign in front of `text`, which is the amount without one. */
export const signed = (value: number, text: string) => (value === 0 ? text : `${value > 0 ? "+" : "−"}${text}`);
export const signedSize = (bytes: number) => signed(bytes, formatSize(Math.abs(bytes)));

export function formatTime(ms: number, formats: Formats): string {
  return timeFormats[formats].format(ms);
}

export function formatDateTime(ms: number | null, formats: Formats): string {
  return ms === null ? "Not known" : `${formatDate(ms, formats)}, ${formatTime(ms, formats)}`;
}

/** "today at 19:12", "yesterday at 08:30" or "14 Nov 2025". */
export function formatWhen(ms: number, formats: Formats, now = new Date()): string {
  const day = new Date(ms).toDateString();
  const yesterday = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1);
  if (day === now.toDateString()) return `today at ${formatTime(ms, formats)}`;
  if (day === yesterday.toDateString()) return `yesterday at ${formatTime(ms, formats)}`;
  return formatDate(ms, formats);
}

/** A time in a recording, such as "3:05" or "1:02:03". */
export function formatSeconds(seconds: number): string {
  const all = Math.floor(seconds);
  const [hours, minutes, rest] = [Math.floor(all / 3600), String(Math.floor(all / 60) % 60), String(all % 60).padStart(2, "0")];
  return hours > 0 ? `${hours}:${minutes.padStart(2, "0")}:${rest}` : `${minutes}:${rest}`;
}

export function capitalise(text: string): string {
  return text.charAt(0).toUpperCase() + text.slice(1);
}
