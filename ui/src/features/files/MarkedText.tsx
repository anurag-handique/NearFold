import type { TextPart } from "../../bridge/types";

/** Text from a document. It is never treated as anything but text. */
export function MarkedText({ parts }: { parts: readonly TextPart[] }) {
  // The parts have no names of their own, and the whole list is replaced at once.
  // oxlint-disable-next-line react/no-array-index-key
  return parts.map((part, index) => (part.hit ? <mark key={index}>{part.text}</mark> : <span key={index}>{part.text}</span>));
}
