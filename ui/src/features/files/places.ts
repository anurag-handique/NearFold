import type { Place } from "../../bridge/types";
import { formatSeconds } from "../../shared/format";

/** Where in a document something is, such as "Page 4". */
export function placeName({ inside, ...place }: Place): string {
  return inside === null ? ownPlace(place) : `${inside}, ${ownPlace(place).replace(/^[A-Z](?=[a-z]+ \d)/, (letter) => letter.toLowerCase())}`;
}

function ownPlace({ kind, number, label, confidence }: Omit<Place, "inside">): string {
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
    time: `At ${formatSeconds(number ?? 0)}`,
    lines: label ? `Line ${at}, ${label}` : `Line ${at}`,
  }[kind];
  return confidence === null ? place : `${place}, read from a picture and may be wrong`;
}
