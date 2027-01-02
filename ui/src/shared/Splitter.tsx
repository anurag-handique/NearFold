import { useRef, type KeyboardEvent, type PointerEvent } from "react";

const STEP = 1;

type SplitterProps = {
  label: string;
  className: string;
  /** Which way the side grows: to the right for one on the left. */
  grows: "left" | "right";
  /** All sizes are in rem, so that they keep to the text size. */
  size: number;
  min: number;
  /** Asked when it is needed, because it may depend on the window. */
  max(): number;
  /** The width now, as it is on the page. */
  measure(): number;
  /** While it is dragged, many times a second. */
  onMove(size: number): void;
  onEnd(size: number): void;
  /** Back to the usual width. */
  onReset(): void;
};

const rem = () => Number.parseFloat(getComputedStyle(document.documentElement).fontSize) || 16;
export const widthOf = (element: Element | null | undefined) => (element?.getBoundingClientRect().width ?? 0) / rem();

/** The edge between two sides. It is dragged, moved with the arrow keys, or pressed twice for the usual width. */
export function Splitter({ label, className, grows, size, min, max, measure, onMove, onEnd, onReset }: SplitterProps) {
  const drag = useRef<{ x: number; from: number; now: number } | null>(null);
  const sign = grows === "right" ? 1 : -1;
  const keep = (wanted: number) => Math.max(min, Math.min(max(), wanted));

  function onPointerMove(event: PointerEvent) {
    const { current } = drag;
    if (!current) return;
    current.now = keep(current.from + (sign * (event.clientX - current.x)) / rem());
    onMove(current.now);
  }
  function stop(saved: boolean) {
    const { current } = drag;
    drag.current = null;
    if (!current || current.now === current.from) return;
    if (!saved) onMove(current.from);
    else onEnd(current.now);
  }
  function onKeyDown(event: KeyboardEvent) {
    const step = { ArrowLeft: -STEP, ArrowRight: STEP }[event.key];
    const next = step ? measure() + sign * step : event.key === "Home" ? min : event.key === "End" ? max() : undefined;
    if (next === undefined) return;
    event.preventDefault();
    onMove(keep(next));
    onEnd(keep(next));
  }

  return (
    // A separator that can be moved is a control of its own, which HTML has no element for.
    // oxlint-disable-next-line jsx-a11y/no-noninteractive-element-interactions
    <div
      // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- <hr> cannot be moved
      role="separator"
      className={`splitter ${className}`}
      aria-label={label}
      aria-orientation="vertical"
      aria-valuenow={Math.round(size)}
      aria-valuemin={min}
      aria-valuemax={Math.max(Math.round(size), 60)}
      title="Drag to resize. Double-click for the usual width."
      // oxlint-disable-next-line jsx-a11y/no-noninteractive-tabindex
      tabIndex={0}
      onPointerDown={(event) => {
        if (event.button !== 0) return;
        event.currentTarget.setPointerCapture(event.pointerId);
        const from = measure();
        drag.current = { x: event.clientX, from, now: from };
      }}
      onPointerMove={onPointerMove}
      onPointerUp={() => stop(true)}
      onPointerCancel={() => stop(false)}
      onDoubleClick={onReset}
      onKeyDown={onKeyDown}
    />
  );
}
