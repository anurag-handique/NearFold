// The moving web and the folding mark of the app's start page, for the page of neofile.online.
// After a change here or in stage-scene.ts: node scripts/website.mjs
import { createStage, type Colour } from "../ui/src/features/overview/stage-scene";

const STILL_AT = 7;
const PACE = 0.6;
const ARRIVED = 2;

const still = matchMedia("(prefers-reduced-motion: reduce)");
const dark = matchMedia("(prefers-color-scheme: dark)");
const svg = document.querySelector("main svg") as SVGElement;
const words = document.querySelector("main div") as HTMLElement;
const canvas = document.createElement("canvas");
canvas.setAttribute("aria-hidden", "true");

const scene = createStage(canvas);
if (scene) {
  const began = performance.now();
  let seconds = STILL_AT;
  let before = began;
  let frame = 0;
  let pointer: { x: number; y: number } | null = null;

  const draw = () => scene.draw(seconds, pointer, still.matches ? ARRIVED : (performance.now() - began) / 1000);
  const step = (now: number) => {
    seconds += Math.min(0.05, Math.max(0, now - before) / 1000) * PACE;
    before = now;
    draw();
    frame = requestAnimationFrame(step);
  };
  const run = () => {
    cancelAnimationFrame(frame);
    if (still.matches || document.hidden) draw();
    else {
      before = performance.now();
      frame = requestAnimationFrame(step);
    }
  };
  const look = () => {
    const accent: Colour = dark.matches ? [0.549, 0.733, 0.902] : [0.169, 0.373, 0.561];
    const [red, green, blue] = accent;
    scene.look({ accent, fold: dark.matches ? [red ** 1.8, green ** 1.8, blue ** 1.8] : [0.106, 0.247, 0.38], dark: dark.matches });
    draw();
  };
  const measure = () => {
    const { clientWidth: width, clientHeight: height } = canvas;
    const mark = svg.getBoundingClientRect();
    const text = words.getBoundingClientRect();
    // The N fills three quarters of its picture.
    const inset = mark.height / 8;
    scene.resize(width, height, Math.min(1.5, devicePixelRatio), {
      mark: { x: mark.x + inset, y: mark.y + inset, width: mark.width - 2 * inset, height: mark.height - 2 * inset },
      text,
    });
    draw();
  };
  canvas.addEventListener("webglcontextlost", () => {
    cancelAnimationFrame(frame);
    canvas.remove();
    svg.style.visibility = "";
  });
  addEventListener("pointermove", (event) => {
    pointer = { x: (event.clientX / canvas.clientWidth) * 2 - 1, y: 1 - (event.clientY / canvas.clientHeight) * 2 };
  });
  document.documentElement.addEventListener("pointerleave", () => {
    pointer = null;
  });
  document.addEventListener("visibilitychange", run);
  still.addEventListener("change", run);
  dark.addEventListener("change", look);
  document.body.prepend(canvas);
  svg.style.visibility = "hidden";
  look();
  new ResizeObserver(measure).observe(canvas);
  measure();
  run();
}
