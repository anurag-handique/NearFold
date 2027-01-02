import { createLucideIcon, type IconNode } from "lucide-react";

const ROWS = [5, 12, 19];
/** A list as the navigation looks: a dot for each icon, and a line for each name. */
const list = (dot: number, from?: number, to?: number): IconNode =>
  ROWS.flatMap((y): IconNode => [
    ["circle", { cx: dot, cy: y, r: 1.5, fill: "currentColor", key: `dot${y}` }],
    ...(from === undefined ? [] : ([["path", { d: `M${from} ${y}H${to}`, key: `line${y}` }]] satisfies IconNode)),
  ]);

export const RailIcons = createLucideIcon("rail-icons", list(12));
export const RailSmall = createLucideIcon("rail-small", list(7, 12, 17));
export const RailFull = createLucideIcon("rail-full", list(4, 9, 21));
