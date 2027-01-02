export type Formats = "system" | "fixed" | "dmy" | "mdy" | "ymd";
export type Clock = "system" | "24" | "12";
export type SizeUnits = "windows" | "decimal" | "binary";

/** What the person chose, for every size and time on the screen. The store sets it before anything is drawn. */
let clock: Clock = "system";
let units: SizeUnits = "windows";
export function chooseFormats(nextClock: Clock, nextUnits: SizeUnits): void {
  clock = nextClock;
  units = nextUnits;
}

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

const UNITS: Record<SizeUnits, { step: number; names: readonly string[] }> = {
  windows: { step: 1024, names: ["KB", "MB", "GB", "TB"] },
  decimal: { step: 1000, names: ["KB", "MB", "GB", "TB"] },
  binary: { step: 1024, names: ["KiB", "MiB", "GiB", "TiB"] },
};

/** 1 KB is 1,024 bytes, as in Windows, unless the person chose otherwise. */
export function formatSize(bytes: number): string {
  const { step, names } = UNITS[units];
  if (bytes < step) return formatCount(bytes, "byte");
  let value = bytes / step;
  let unit = 0;
  // 1,023.95 would be shown as 1,024.0, so it moves up a unit.
  while (value >= step - 0.05 && unit < names.length - 1) {
    value /= step;
    unit += 1;
  }
  return `${unit === 0 ? whole.format(Math.round(value)) : oneDecimal.format(value)} ${names[unit]}`;
}

const numbers = { day: "2-digit", month: "2-digit", year: "numeric" } as const;
const dateFormats: Record<Formats, Intl.DateTimeFormat> = {
  system: new Intl.DateTimeFormat(undefined, { dateStyle: "medium" }),
  fixed: new Intl.DateTimeFormat("en-GB", { day: "2-digit", month: "short", year: "numeric" }),
  dmy: new Intl.DateTimeFormat("en-GB", numbers),
  mdy: new Intl.DateTimeFormat("en-US", numbers),
  // Swedish writes dates as the international standard does.
  ymd: new Intl.DateTimeFormat("sv-SE", numbers),
};
const timeFormats = {
  system: new Intl.DateTimeFormat(undefined, { timeStyle: "short" }),
  "24": new Intl.DateTimeFormat("en-GB", { hour: "2-digit", minute: "2-digit" }),
  "12": new Intl.DateTimeFormat("en-AU", { hour: "numeric", minute: "2-digit", hour12: true }),
};

export function formatDate(ms: number | null, formats: Formats): string {
  return ms === null ? "Not known" : dateFormats[formats].format(ms);
}

/** Months are always written as words. */
const named = (formats: Formats) => (formats === "system" ? "system" : "fixed");

const monthFormats = {
  system: new Intl.DateTimeFormat(undefined, { month: "short", year: "numeric", timeZone: "UTC" }),
  fixed: new Intl.DateTimeFormat("en-GB", { month: "short", year: "numeric", timeZone: "UTC" }),
};

/** `month` starts at 1. */
export function formatMonth(year: number, month: number, formats: Formats): string {
  return monthFormats[named(formats)].format(Date.UTC(year, month - 1));
}

const shortMonths = {
  system: new Intl.DateTimeFormat(undefined, { month: "short", timeZone: "UTC" }),
  fixed: new Intl.DateTimeFormat("en-GB", { month: "short", timeZone: "UTC" }),
};

/** For an axis. `month` starts at 1. */
export function formatShortMonth(month: number, formats: Formats): string {
  return shortMonths[named(formats)].format(Date.UTC(2024, month - 1));
}

/** A change, with its sign in front of `text`, which is the amount without one. */
export const signed = (value: number, text: string) => (value === 0 ? text : `${value > 0 ? "+" : "−"}${text}`);
export const signedSize = (bytes: number) => signed(bytes, formatSize(Math.abs(bytes)));

export function formatTime(ms: number, formats: Formats): string {
  // Before there was a choice of the clock, fixed formats had 24 hours.
  return timeFormats[clock === "system" && formats === "fixed" ? "24" : clock].format(ms);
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
