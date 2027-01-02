import { useEffect, useRef } from "react";
import { useApp } from "../../app/context";
import { stillness } from "../../shared/stillness";

const LEVEL_MS = 90;
const STEP = 6;
const HEIGHT = 40;
const LEAST = 3;

/** The voice as bars: each is how loud the microphone was for a moment, the newest on the right. In silence they are dots. */
export function Wave({ live, bars = 30 }: { live: boolean; bars?: number }) {
  const { store } = useApp();
  const row = useRef<SVGGElement>(null);
  useEffect(() => {
    if (!live) return undefined;
    let over = false;
    let frame = 0;
    let level = 0;
    let moved = performance.now();
    const still = stillness();
    const levels = Array.from({ length: bars + 1 }, () => 0);
    const ask = setInterval(() => {
      store.core.voiceLevel().then(
        (now) => {
          level = now;
        },
        () => undefined,
      );
      levels.shift();
      levels.push(level);
      moved = performance.now();
      for (const [at, bar] of [...(row.current?.children ?? [])].entries()) {
        // With less motion nothing travels: all bars show how loud it is now.
        const loud = still ? level : (levels[at] ?? 0);
        const tall = LEAST + (loud / 100) * (HEIGHT - LEAST);
        bar.setAttribute("y", String((HEIGHT - tall) / 2));
        bar.setAttribute("height", String(tall));
      }
    }, LEVEL_MS);
    // Between two levels the row slides on, so that it flows. Nothing of React runs for it.
    const slide = () => {
      if (over) return;
      row.current?.setAttribute("transform", `translate(${-STEP * Math.min(1, (performance.now() - moved) / LEVEL_MS)} 0)`);
      frame = requestAnimationFrame(slide);
    };
    if (!still) frame = requestAnimationFrame(slide);
    return () => {
      over = true;
      clearInterval(ask);
      cancelAnimationFrame(frame);
    };
  }, [live, bars, store]);
  return (
    <svg className="wave" width={bars * STEP} height={HEIGHT} viewBox={`0 0 ${bars * STEP} ${HEIGHT}`} aria-hidden>
      <g ref={row}>
        {Array.from({ length: bars + 1 }, (_, at) => (
          // oxlint-disable-next-line react/no-array-index-key -- the bars never change places
          <rect key={at} x={at * STEP + 1.5} y={(HEIGHT - LEAST) / 2} width={3} height={LEAST} rx={1.5} />
        ))}
      </g>
    </svg>
  );
}
