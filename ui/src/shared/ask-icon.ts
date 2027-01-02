import { createLucideIcon } from "lucide-react";

/** The sign for Ask wherever it appears: a speech bubble with a sparkle in its corner. */
export const AskIcon = createLucideIcon("AskIcon", [
  ["path", { d: "M13 3H5a2 2 0 0 0-2 2v16l4-4h12a2 2 0 0 0 2-2v-3", key: "bubble" }],
  ["path", { d: "M18 2l1.1 2.9L22 6l-2.9 1.1L18 10l-1.1-2.9L14 6l2.9-1.1z", key: "sparkle" }],
]);
