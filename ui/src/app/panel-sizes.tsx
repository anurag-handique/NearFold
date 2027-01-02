import { useLayoutEffect } from "react";
import { Splitter, widthOf } from "../shared/Splitter";
import { useSetting } from "./context";

/** As stored: a width in pixels at a text size of 100%, or "auto". */
const PIXELS = 16;
const USUAL = "auto";
const RAIL = { usual: 5.25, min: 5.25, max: 15, icons: 3.25 };
const DETAILS = { style: "--details-width", usual: 18.75, min: 15, share: 0.65 };

const toRem = (value: string): number | null => (value === USUAL ? null : Number(value) / PIXELS);
const toValue = (size: number): string => String(Math.round(size * PIXELS));

/** The page reads the width from a style, so that dragging moves the edge without rendering the lists again. */
function showSize(style: string, size: number | null) {
  const { dataset, style: page } = document.documentElement;
  if (size === null) page.removeProperty(style);
  else page.setProperty(style, `${size}rem`);
  // Only a width that the person chose changes the buttons in the pane.
  if (style === DETAILS.style) {
    if (size === null) delete dataset["detailsSized"];
    else dataset["detailsSized"] = "";
  }
}

function useSize(key: "appearance.railWidth" | "appearance.detailsWidth", style: string) {
  const { value, set } = useSetting(key);
  const size = toRem(value);
  // Only when the stored width changes, or news from a scan would pull the edge back while it is dragged.
  useLayoutEffect(() => {
    showSize(style, size);
  }, [size, style]);
  return { size, show: (now: number | null) => showSize(style, now), set: (now: number | null) => set(now === null ? USUAL : toValue(now)) };
}

/** The right edge of the navigation. Dragged past its narrowest, only the icons stay, and dragged out again the names are back. */
export function RailSplitter() {
  const { size, show, set } = useSize("appearance.railWidth", "--rail-width");
  const names = useSetting("appearance.sidebar");
  const right = useSetting("appearance.railSide").value === "right";
  const iconsOnly = names.value === "icons";
  const edge = (RAIL.icons + RAIL.min) / 2;
  const fold = (now: number) => {
    const wanted = now < edge ? "icons" : "names";
    if (wanted !== names.value) names.set(wanted);
  };
  return (
    <Splitter
      label="Width of the navigation"
      className="splitter-rail"
      grows={right ? "left" : "right"}
      size={iconsOnly ? RAIL.icons : (size ?? RAIL.usual)}
      min={RAIL.icons}
      max={() => RAIL.max}
      measure={() => widthOf(document.querySelector(".rail"))}
      onMove={(now) => {
        fold(now);
        if (now >= edge) show(Math.max(RAIL.min, now));
      }}
      onEnd={(now) => {
        fold(now);
        if (now >= edge) set(Math.max(RAIL.min, now));
        else show(size);
      }}
      onReset={() => {
        names.set("names");
        set(null);
      }}
    />
  );
}

/** The left edge of the details pane. The list of files takes what the pane leaves, and never less than a third. */
export function DetailsSplitter() {
  const { size, show, set } = useSize("appearance.detailsWidth", DETAILS.style);
  return (
    <Splitter
      label="Width of the details pane"
      className="splitter-details"
      grows="left"
      size={size ?? DETAILS.usual}
      min={DETAILS.min}
      max={() => widthOf(document.querySelector(".files")) * DETAILS.share}
      measure={() => widthOf(document.querySelector(".details"))}
      onMove={show}
      onEnd={set}
      onReset={() => set(null)}
    />
  );
}

/** Wide enough for the names beside the icons. The same as in app.css. */
const BESIDE = 8.5;
const FULL = 12;
export type RailMode = "icons" | "small" | "full";

/** The three looks of the navigation: only icons, names under them, or names beside them. */
export function useRailMode(): [RailMode, (mode: RailMode) => void] {
  const names = useSetting("appearance.sidebar");
  const width = useSetting("appearance.railWidth");
  const size = toRem(width.value) ?? RAIL.usual;
  const now = names.value === "icons" ? "icons" : size >= BESIDE ? "full" : "small";
  return [
    now,
    (mode) => {
      names.set(mode === "icons" ? "icons" : "names");
      if (mode === "small" && size >= BESIDE) width.set(USUAL);
      if (mode === "full" && size < BESIDE) width.set(toValue(FULL));
    },
  ];
}

/** Puts both sides back to their usual width, or undefined when they have it. */
export function useUsualSizes(): (() => void) | undefined {
  const rail = useSetting("appearance.railWidth");
  const details = useSetting("appearance.detailsWidth");
  if (rail.value === USUAL && details.value === USUAL) return undefined;
  return () => {
    rail.set(USUAL);
    details.set(USUAL);
  };
}
