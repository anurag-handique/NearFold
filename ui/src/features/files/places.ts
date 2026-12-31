import type { Place } from "../../bridge/types";

/** Where in a document something is, such as "Page 4". */
export function placeName({ kind, number, label, confidence }: Place): string {
  // A photo has no pages.
  if (kind === "page" && number === null) return "In the picture, and may be wrong";
  const at = number ?? "";
  const place = {
    page: `Page ${at}`,
    slide: `Slide ${at}`,
    slideNotes: `Notes of slide ${at}`,
    sheet: `${label ?? "Sheet"}, row ${at}`,
    row: `Row ${at}`,
    section: label ?? `Paragraph ${at}`,
    note: label ?? "Note",
    lines: label ? `Line ${at}, ${label}` : `Line ${at}`,
  }[kind];
  return confidence === null ? place : `${place}, read from a picture and may be wrong`;
}
