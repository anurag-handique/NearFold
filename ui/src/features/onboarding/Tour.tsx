import { useEffect, useMemo, useRef, useState } from "react";
import { useAppState } from "../../app/context";
import { Button } from "../../shared/controls";
import { Mark } from "../../shared/Mark";
import { PRODUCT_NAME } from "../../shared/product";
import { LegalLinks } from "./Legal";
import { Motion, useStandsStill } from "./motion";
import { tourScenes, type Scene } from "./pictures";
import "./onboarding.css";

/** The first round is quick, because the person waits for it. After that the pictures go on at their own speed. */
const QUICK = 2.05;

const WORDS = [
  "Getting things ready for you",
  `Personalising ${PRODUCT_NAME} for you`,
  "Preparing your search",
  "Making your Overview ready",
  "Almost ready",
];

/** The scene of a turn, and the part of the whole tour where it starts and ends. */
function placeOf(scenes: Scene[], turn: number) {
  const index = turn % scenes.length;
  const total = scenes.reduce((sum, { length }) => sum + length, 0);
  const before = scenes.slice(0, index).reduce((sum, { length }) => sum + length, 0);
  const scene = scenes[index]!;
  return { index, scene, start: before / total, end: (before + scene.length) / total };
}

/** Welcome: shows each feature once, then offers to start. */
export function Tour({ seen, onNext }: { seen: boolean; onNext(): void }) {
  const state = useAppState();
  const { organise } = state;
  const ai = state.ai !== null;
  const voice = state.voice !== null;
  const texts = state.texts !== null;
  const vault = state.vault !== null;
  const scenes = useMemo(() => tourScenes({ ai, voice, texts, vault, organise }), [ai, voice, texts, vault, organise]);
  const still = useStandsStill();
  const [turn, setTurn] = useState(0);
  const heading = useRef<HTMLHeadingElement>(null);
  const page = useRef<HTMLElement>(null);

  const ready = seen || still || turn >= scenes.length;
  const { index, scene, start, end } = placeOf(scenes, turn);

  useEffect(() => heading.current?.focus(), []);

  useEffect(() => {
    if (!page.current) return undefined;
    const { scene: shown, start: from, end: to } = placeOf(scenes, turn);
    const speed = ready ? 1 : QUICK;
    const motion = new Motion(page.current, speed);
    if (!still) {
      shown.play(motion);
      motion.rise(".tour-words-shown .tour-headline", 40, 460, 12);
      motion.rise(".tour-words-shown .tour-detail", 110, 460, 12);
      motion.grow(".tour-bar i", 0, shown.length, from, to, "linear");
    }
    const timer = setTimeout(() => setTurn(turn + 1), shown.length / speed);
    return () => {
      clearTimeout(timer);
      motion.stop();
    };
  }, [turn, scenes, ready, still]);

  return (
    <main className="tour" ref={page}>
      <section className="tour-side">
        <h1 className="tour-brand" ref={heading} tabIndex={-1}>
          <Mark />
          <span className="hidden">Welcome to </span>
          {PRODUCT_NAME}
        </h1>
        <div className="tour-words">
          {scenes.map(({ name, headline, detail, ai: needsAi }, each) => (
            <div key={name} className={each === index ? "tour-words-shown" : undefined}>
              {needsAi && <p className="tour-above muted">Private AI on your PC</p>}
              <h2 className="tour-headline">
                {headline[0]} <br />
                {headline[1]}
              </h2>
              <p className="tour-detail muted">{detail}</p>
              {needsAi && <p className="tour-note small muted">Optional. Needs an AI model, downloaded once.</p>}
            </div>
          ))}
        </div>
        <div className="tour-next">
          {ready ? (
            <Button look="main" className="tour-start" onClick={onNext}>
              Get started
            </Button>
          ) : (
            <div className="tour-progress">
              <output>{WORDS[Math.floor((index * WORDS.length) / scenes.length)]}</output>
              <progress className="hidden" aria-label="Tour of the features" value={end} />
              <div className="tour-bar" aria-hidden="true">
                <i style={{ transform: `scaleX(${start})` }} />
              </div>
            </div>
          )}
        </div>
        <LegalLinks />
      </section>
      <div className="tour-show" aria-hidden="true">
        <div className="tour-window">
          <div className="tour-title">
            <Mark />
            <span>{PRODUCT_NAME}</span>
            <svg viewBox="0 0 10 10">
              <path d="M0 5h10" />
            </svg>
            <svg viewBox="0 0 10 10">
              <path d="M.5.5h9v9h-9z" />
            </svg>
            <svg viewBox="0 0 10 10">
              <path d="M0 0l10 10M10 0L0 10" />
            </svg>
          </div>
          <div key={scene.name} className="tour-picture">
            {scene.picture}
          </div>
        </div>
        <div className="tour-names">
          {scenes.map(({ name }) => (
            <span key={name} className={name === scene.name ? "tour-name-shown" : undefined}>
              {name}
            </span>
          ))}
        </div>
      </div>
    </main>
  );
}
