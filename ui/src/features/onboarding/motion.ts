import { useState } from "react";
import { useSetting } from "../../app/context";

/** The curves Windows uses: things arrive fast and settle softly, and leave by speeding up. */
export const IN = "cubic-bezier(.1,.9,.2,1)";
export const MOVE = "cubic-bezier(.55,.55,0,1)";
export const OUT = "cubic-bezier(.9,.1,1,.2)";
export const POP = "cubic-bezier(.3,1.5,.5,1)";

/** Whether pictures stand still: asked for in Settings or in the system, or not supported. */
export function useStandsStill(): boolean {
  const { value } = useSetting("appearance.reduceMotion");
  const [system] = useState(() => !("animate" in Element.prototype) || window.matchMedia("(prefers-reduced-motion: reduce)").matches);
  return system || value === "on";
}

/** The movements of one picture. They start together, run at one speed and stop together. */
export class Motion {
  #running: Animation[] = [];
  #frame = 0;

  constructor(
    readonly root: HTMLElement,
    readonly speed = 1,
  ) {}

  all(selector: string): HTMLElement[] {
    return [...this.root.querySelectorAll<HTMLElement>(selector)];
  }

  move(target: string | Element | undefined, frames: Keyframe[], delay: number, duration: number, easing = IN, fill: FillMode = "both") {
    const element = typeof target === "string" ? this.root.querySelector(target) : target;
    if (!element) return;
    const animation = element.animate(frames, { delay, duration, easing, fill });
    animation.playbackRate = this.speed;
    this.#running.push(animation);
  }

  rise(target: string | Element | undefined, delay: number, duration = 500, distance = 16) {
    this.move(target, [{ opacity: 0, transform: `translateY(${distance}px)` }, { opacity: 1, transform: "none" }], delay, duration);
  }

  slide(target: string | Element | undefined, delay: number, duration: number, distance: number) {
    this.move(target, [{ opacity: 0, transform: `translateX(${distance}px)` }, { opacity: 1, transform: "none" }], delay, duration);
  }

  grow(target: string | Element | undefined, delay: number, duration: number, from = 0, to = 1, easing = MOVE, fill: FillMode = "both") {
    this.move(target, [{ transform: `scaleX(${from})` }, { transform: `scaleX(${to})` }], delay, duration, easing, fill);
  }

  fade(target: string | Element | undefined, delay: number, duration: number, from: number, to: number) {
    this.move(target, [{ opacity: from }, { opacity: to }], delay, duration, "ease-in", from > to ? "forwards" : "both");
  }

  press(target: string | Element | undefined, delay: number) {
    this.move(target, [{ transform: "none" }, { transform: "scale(.94)" }, { transform: "none" }], delay, 240, "ease-out");
  }

  /** Shows a line of text from left to right, in steps of a letter or smoothly. */
  write(target: string | Element | undefined, delay: number, duration: number, letters?: number) {
    this.move(
      target,
      [{ clipPath: "inset(0 100% 0 0)" }, { clipPath: "inset(0)" }],
      delay,
      duration,
      letters ? `steps(${letters})` : "ease-out",
    );
  }

  /** Calls `show` with 0 to 1 while the time passes. */
  count(delay: number, duration: number, show: (part: number) => void) {
    const start = performance.now();
    const next = () => {
      const part = Math.max(0, Math.min(1, ((performance.now() - start) * this.speed - delay) / duration));
      show(part);
      if (part < 1) this.#frame = requestAnimationFrame(next);
    };
    next();
  }

  stop() {
    cancelAnimationFrame(this.#frame);
    for (const animation of this.#running) animation.cancel();
    this.#running = [];
  }
}
