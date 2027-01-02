import { CalendarClock, Info, ReceiptText } from "lucide-react";

/** Ready to ask with one click. The first two are answered from the documents, if they say; the last one about the app. */
export const READY = [
  [CalendarClock, "Next payment due", "When is my next payment due?"],
  [ReceiptText, "Latest invoice", "What is on my latest invoice?"],
  [Info, "What can you do?", "What can you do?"],
] as const;
