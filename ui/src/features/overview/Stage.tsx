import { useEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import { useMedia, useTheme } from "../../app/appearance";
import { useSetting } from "../../app/context";
import { Mark } from "../../shared/Mark";
import { PRODUCT_NAME } from "../../shared/product";
import type { Colour, StageLook, StageScene } from "./stage-scene";
import { playWelcome, welcomeIsOver } from "./welcome-sound";

/** More dots than this cost the graphics card much and show little. */
const MOST_SCALE = 1.25;
/** Enough for a picture that is blurred afterwards. */
const SOFT_SCALE = 0.6;
/** Where a picture that stands still was stopped. */
const STILL_AT = 7;
/** How fast the web flows, where 1 is as its waves were drawn. */
const PACE = 0.6;

/** A little after the mark has unfolded, in seconds. */
const ARRIVED = 2;

/** The colours as the page has them now. In the dark theme the pressed accent is lighter, so the fold is worked out. */
function lookOf(element: Element, dark: boolean): StageLook {
  const style = getComputedStyle(element);
  const read = (name: string): Colour => {
    const value = Number.parseInt(style.getPropertyValue(name).trim().slice(1), 16);
    return [((value >> 16) & 255) / 255, ((value >> 8) & 255) / 255, (value & 255) / 255];
  };
  const accent = read("--accent");
  const [red, green, blue] = accent;
  return { accent, fold: dark ? [red ** 1.8, green ** 1.8, blue ** 1.8] : read("--accent-pressed"), dark };
}

type Waves = {
  /** The waves fill this. */
  holder: RefObject<HTMLElement | null>;
  /** The horizon is behind the middle of it. */
  brand: RefObject<HTMLElement | null>;
  /** The waves keep away from these. */
  words: RefObject<HTMLElement | null>;
  /** When the mark in place of `brand` began to unfold, or null while it waits. Without this there is no mark. */
  began?: RefObject<number | null>;
  /** The page blurs them. */
  soft?: boolean;
};

/** Moving waves. Without a graphics card that can draw them nothing comes, and `drawn` stays false. */
export function useWaves({ holder, brand, words, began, soft }: Waves) {
  const [drawn, setDrawn] = useState(false);
  /** Whether the picture is there, or is known not to come. */
  const [settled, setSettled] = useState(false);
  const theme = useTheme();
  const accent = useSetting("appearance.accent").value;
  const systemStill = useMedia("(prefers-reduced-motion: reduce)");
  const wantsStill = useSetting("appearance.reduceMotion").value === "on";
  const eco = useSetting("performance.mode").value === "eco";
  const still = systemStill || wantsStill || eco;

  useEffect(() => {
    const box = holder.current;
    if (!box) return undefined;
    // A new one each time: a canvas whose context was given back cannot be used again.
    const canvas = document.createElement("canvas");
    canvas.setAttribute("aria-hidden", "true");
    canvas.dataset["accent"] = accent;
    let scene: StageScene | null = null;
    let gone = false;
    let frame = 0;
    let before = 0;
    let seconds = STILL_AT;

    /** A window that has just opened may not have the focus yet, so only losing it counts. */
    let away = false;
    let pointer: { x: number; y: number } | null = null;

    const unfolding = () => (!began ? -1 : still ? ARRIVED : began.current === null ? -1 : (performance.now() - began.current) / 1000);
    const arrived = () => !began || unfolding() >= ARRIVED;
    const draw = () => scene?.draw(seconds, pointer, unfolding());
    const step = (now: number) => {
      // After a pause it goes on where it was.
      seconds += Math.min(0.05, (now - before) / 1000) * PACE;
      before = now;
      draw();
      // A mark that is on its way gets there first.
      if (!away || !arrived()) frame = requestAnimationFrame(step);
    };
    const run = () => {
      cancelAnimationFrame(frame);
      if (!scene || gone) return;
      // It costs the graphics card something, so it rests while the person works in another window.
      if (still || document.hidden || (away && arrived())) draw();
      else {
        before = performance.now();
        frame = requestAnimationFrame(step);
      }
    };
    const back = () => {
      away = false;
      run();
    };
    const rest = () => {
      away = true;
      run();
    };
    const measure = () => {
      if (!scene || !brand.current || !words.current) return;
      const origin = box.getBoundingClientRect();
      if (origin.width === 0 || origin.height === 0) return;
      const place = (element: Element) => {
        const { x, y, width, height } = element.getBoundingClientRect();
        return { x: x - origin.x, y: y - origin.y, width, height };
      };
      const mark = place(brand.current);
      const text = place(words.current);
      // The name under the mark belongs to the words.
      const top = mark.y + mark.height;
      scene.resize(origin.width, origin.height, soft ? SOFT_SCALE : Math.min(MOST_SCALE, devicePixelRatio), { mark, text: { ...text, y: top, height: text.y + text.height - top } });
      draw();
    };
    const move = (event: PointerEvent) => {
      const { x, y, width, height } = canvas.getBoundingClientRect();
      const [across, down] = [(event.clientX - x) / width, (event.clientY - y) / height];
      pointer = across >= 0 && across <= 1 && down >= 0 && down <= 1 ? { x: across * 2 - 1, y: 1 - down * 2 } : null;
    };
    const leave = () => {
      pointer = null;
    };
    const lost = (event: Event) => {
      event.preventDefault();
      cancelAnimationFrame(frame);
      scene = null;
      if (!gone) setDrawn(false);
    };
    const sizes = new ResizeObserver(measure);

    void import("./stage-scene").then(({ createStage }) => {
      if (gone) return;
      scene = createStage(canvas);
      setSettled(true);
      if (!scene) return;
      scene.look(lookOf(box, theme === "dark"));
      box.append(canvas);
      canvas.addEventListener("webglcontextlost", lost);
      document.addEventListener("visibilitychange", run);
      addEventListener("focus", back);
      addEventListener("blur", rest);
      if (!still) {
        addEventListener("pointermove", move, { passive: true });
        document.documentElement.addEventListener("pointerleave", leave);
      }
      sizes.observe(box);
      if (words.current) sizes.observe(words.current);
      measure();
      setDrawn(true);
      run();
    });
    return () => {
      gone = true;
      cancelAnimationFrame(frame);
      sizes.disconnect();
      document.removeEventListener("visibilitychange", run);
      removeEventListener("focus", back);
      removeEventListener("blur", rest);
      removeEventListener("pointermove", move);
      document.documentElement.removeEventListener("pointerleave", leave);
      scene?.dispose();
      canvas.remove();
    };
  }, [theme, accent, still, holder, brand, words, began, soft]);

  return { drawn, settled, still };
}

/** The mark above moving waves, with the words of the page on it. Without a graphics card that can draw it, the plain mark. */
export function Stage({ children }: { children: ReactNode }) {
  const holder = useRef<HTMLDivElement>(null);
  const brand = useRef<HTMLDivElement>(null);
  const words = useRef<HTMLDivElement>(null);
  /** It unfolds once each time the app is opened. */
  const began = useRef<number | null>(welcomeIsOver() ? Number.NEGATIVE_INFINITY : null);
  const [waits, setWaits] = useState(() => !welcomeIsOver());
  const { drawn, settled, still } = useWaves({ holder, brand, words, began });

  // The sound waits for the picture, and the mark for the sound, so that they come together.
  useEffect(() => {
    if (!settled) return undefined;
    return playWelcome(() => {
      began.current = performance.now();
      setWaits(false);
    });
  }, [settled]);

  return (
    <div className="stage" data-waits={(waits && !still) || undefined}>
      <div ref={holder} className="stage-picture" />
      <div className="page overview-start">
        <div className="overview-brand">
          <div ref={brand} className="stage-mark" data-drawn={drawn || undefined}>
            <Mark />
          </div>
          <span>{PRODUCT_NAME}</span>
        </div>
        <div ref={words} className="stage-words">
          {children}
        </div>
      </div>
    </div>
  );
}
