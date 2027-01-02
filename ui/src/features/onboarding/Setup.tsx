import {
  Check,
  FileText,
  Film,
  Image,
  Lock,
  MousePointer2,
  Music,
  Presentation,
  ScrollText,
  Search,
  Table,
  type LucideIcon,
} from "lucide-react";
import { useEffect, useRef, useState, type CSSProperties } from "react";
import { useAppState, useKeys } from "../../app/context";
import { Button } from "../../shared/controls";
import { Mark } from "../../shared/Mark";
import { PRODUCT_NAME } from "../../shared/product";
import { IN, MOVE, Motion, OUT, POP, useStandsStill } from "./motion";
import "./onboarding.css";
import { AskIcon } from "../../shared/ask-icon";

/** The same colours as in the charts: a type of file keeps its colour. */
const TILES = {
  document: [FileText, 1],
  sheet: [Table, 6],
  slides: [Presentation, 7],
  pdf: [ScrollText, 3],
  photo: [Image, 2],
  video: [Film, 4],
  music: [Music, 5],
} satisfies Record<string, [LucideIcon, number]>;
type Kind = keyof typeof TILES;

const color = (number: number) => ({ "--tile": `var(--chart-${number})` }) as CSSProperties;

function Tile({ kind, className = "" }: { kind: Kind; className?: string }) {
  const [Icon, number] = TILES[kind];
  return (
    <span className={`setup-tile ${className}`} style={color(number)}>
      <Icon />
    </span>
  );
}

const FOLDERS = [
  ["Documents", 1, "pdf", "sheet"],
  ["Work", 2, "document", "slides"],
  ["Photos", 3, "photo", "video"],
] as const;

const FLYING: Kind[] = ["document", "pdf", "sheet", "photo", "slides", "video", "music", "document", "photo", "pdf", "sheet", "slides"];

const FOUND = [
  ["pdf", "Energy-January.pdf", "Page 1"],
  ["sheet", "Home-budget.xlsx", "Sheet: Bills"],
  ["slides", "Saving-energy.pptx", "Slide 8"],
  ["document", "Moving-house.docx", "Section 2"],
] as const;

function FoldersPicture() {
  return (
    <>
      <div className="setup-folders">
        {FOLDERS.map(([name, number, first, second]) => (
          <div key={name} className="setup-folder" style={color(number)}>
            <div className="setup-folder-box">
              <b className="setup-back" />
              <Tile kind={first} className="setup-first" />
              <Tile kind={second} className="setup-second" />
              <b className="setup-front" />
              <span className="setup-tick">
                <Check />
              </span>
            </div>
            {name}
          </div>
        ))}
      </div>
      <MousePointer2 className="setup-pointer" />
    </>
  );
}

const over = (folder: number) => ({ transform: `translate(${118 + folder * 168}px,176px)` });

function playFolders(motion: Motion) {
  motion.all(".setup-folder").forEach((folder, index) => {
    const at = 900 + index * 1150;
    const part = (name: string) => folder.querySelector(name) ?? undefined;
    motion.move(
      folder,
      [{ opacity: 0, transform: "translateY(36px) scale(.9)" }, { opacity: 1, transform: "none" }],
      120 + index * 90,
      600,
    );
    motion.press(part(".setup-folder-box"), at);
    motion.move(part(".setup-front"), [{ transform: "none" }, { transform: "rotateX(-32deg)" }], at + 120, 500);
    motion.move(part(".setup-first"), [{ transform: "none" }, { transform: "translate(-4px,-44px) rotate(-9deg)" }], at + 160, 620, POP);
    motion.move(part(".setup-second"), [{ transform: "none" }, { transform: "translate(4px,-38px) rotate(8deg)" }], at + 230, 620, POP);
    motion.move(part(".setup-tick"), [{ transform: "scale(0)" }, { transform: "scale(1)" }], at + 380, 380, POP);
  });
  const pointer = ".setup-pointer";
  motion.move(pointer, [{ transform: "translate(470px,340px)", opacity: 0 }, { ...over(0), opacity: 1 }], 200, 700, MOVE);
  motion.move(pointer, [over(0), over(1)], 1380, 620, MOVE, "forwards");
  motion.move(pointer, [over(1), over(2)], 2530, 620, MOVE, "forwards");
  motion.move(pointer, [{ ...over(2), opacity: 1 }, { transform: "translate(500px,330px)", opacity: 0 }], 4300, 600, OUT, "forwards");
}

function IndexPicture({ ai }: { ai: boolean }) {
  return (
    <>
      {FLYING.map((kind, index) => (
        <Tile key={index} kind={kind} className="setup-flying" />
      ))}
      <div className="setup-hub">
        <Mark />
      </div>
      <div className="setup-index">
        <p>
          <span>Building your private index</span>
          <b className="setup-percent">100%</b>
        </p>
        <div className="tour-bar">
          <i />
        </div>
        <div className="setup-private">
          <b>
            <Lock className="icon" />
            Private by design
          </b>
          <p className="small muted">{`Your files, ${ai ? "index and AI" : "and index"} stay on this PC. Nothing is uploaded.`}</p>
        </div>
      </div>
    </>
  );
}

const HEIGHTS = [-70, 40, -10, 70, -90, 0];

function playIndex(motion: Motion) {
  motion.move(".setup-hub", [{ opacity: 0, transform: "scale(.6)" }, { opacity: 1, transform: "none" }], 60, 520, POP);
  motion.rise(".setup-index", 180, 500, 20);
  motion.all(".setup-flying").forEach((tile, index) => {
    const side = index % 2 ? 1 : -1;
    const height = HEIGHTS[index % HEIGHTS.length]!;
    const at = 500 + index * 270;
    motion.move(
      tile,
      [
        { transform: `translate(${side * 300}px,${height}px) rotate(${side * 14}deg)`, opacity: 0 },
        {
          transform: `translate(${side * 170}px,${height * 0.9}px) rotate(${side * 6}deg)`,
          opacity: 1,
          offset: 0.45,
          easing: "cubic-bezier(.6,0,.8,.3)",
        },
        { transform: "translate(0,0) scale(.35)", opacity: 1, offset: 0.97 },
        { transform: "translate(0,0) scale(.3)", opacity: 0 },
      ],
      at,
      1100,
      "ease-out",
    );
    motion.move(".setup-hub .mark", [{ scale: 1 }, { scale: 1.05 }, { scale: 1 }], at + 1020, 220, "ease-out", "none");
  });
  motion.grow(".tour-bar i", 1500, 3400, 0, 1, "linear");
  const percent = motion.all(".setup-percent")[0];
  motion.count(1500, 3400, (part) => {
    if (percent) percent.textContent = `${Math.round(part * 100)}%`;
  });
  motion.rise(".setup-private", 5000, 420, 8);
}

const WORDS = "electricity bill";
const QUESTION = "When is my electricity bill due?";
const LINES = [88, 70, 0, 100, 92, 78, 95, 60];

function Results({ of }: { of: readonly (typeof FOUND)[number][] }) {
  return of.map(([kind, name, where]) => (
    <div key={name} className="setup-result">
      <Tile kind={kind} />
      <div>
        <b>{name}</b>
        <p className="small muted">{where}</p>
      </div>
    </div>
  ));
}

/** With AI a question and its answer, else a search. The files are examples. */
function FindPicture({ ai }: { ai: boolean }) {
  return (
    <>
      <div className="setup-search">
        {ai ? <AskIcon className="icon" /> : <Search className="icon" />}
        <span className="pic-typed">{ai ? QUESTION : WORDS}</span>
        <i />
      </div>
      <div className="setup-found">
        {ai && (
          <div className="setup-answer">
            <p>
              Your electricity bill is due on <b>28&nbsp;January</b>.
            </p>
            <p className="small muted">Answered on this PC, from 2 sources</p>
          </div>
        )}
        <div className="setup-results">
          <div className="setup-picked" />
          <Results of={ai ? FOUND.slice(0, 2) : FOUND} />
        </div>
      </div>
      <div className="pic-page setup-page">
        <small>Page 1</small>
        {LINES.map((width) =>
          width ? (
            <u key={width} style={{ width: `${width}%` }} />
          ) : (
            <p key="found">
              <s />
              {ai ? "Due on 28 January" : "Electricity bill"}
            </p>
          ),
        )}
      </div>
    </>
  );
}

function playFind(motion: Motion) {
  motion.rise(".setup-search", 60, 480, -16);
  const typed = motion.all(".pic-typed")[0];
  const letters = typed?.textContent.length ?? 0;
  motion.write(".pic-typed", 600, 1100, letters);
  const width = typed?.offsetWidth ?? 0;
  motion.move(".setup-search i", [{ transform: `translateX(${-width}px)` }, { transform: "none" }], 600, 1100, `steps(${letters})`);
  motion.rise(".setup-answer", 1750, 560, 26);
  motion.all(".setup-result").forEach((result, index) => motion.rise(result, (motion.all(".setup-answer").length ? 2250 : 1750) + index * 80, 560, 26));
  motion.move(".setup-picked", [{ opacity: 0, transform: "scaleX(.9)" }, { opacity: 1, transform: "none" }], 2900, 260);
  motion.move(".pic-page", [{ opacity: 0, transform: "translate(60px,24px) scale(.94)" }, { opacity: 1, transform: "none" }], 3050, 640, IN);
  motion.grow(".pic-page s", 3650, 520);
}

const steps = (search: string, texts: boolean, ai: boolean) => [
  {
    title: "Choose your folders",
    detail: `Add the places your everyday life is in: documents, bills, work and photos. ${PRODUCT_NAME} opens nothing outside them.`,
    picture: <FoldersPicture />,
  },
  {
    title: "Build your private index",
    detail: `${PRODUCT_NAME} reads your files and keeps the index on this PC. ${ai ? "Search and AI both work from it. " : ""}Carry on working, and pause whenever you like.`,
    picture: <IndexPicture ai={ai} />,
  },
  {
    title: ai ? "Search, or just ask" : "Find what you need",
    detail: ai
      ? `Press ${search} to search for what you remember, or ask a question in plain language. ${PRODUCT_NAME} answers from your documents and shows its sources.`
      : `Press ${search} and type what you remember, such as “electricity bill”. ${PRODUCT_NAME} shows the file${texts ? " and the page it is on" : ""}.`,
    picture: <FindPicture ai={ai} />,
  },
];

/** How each picture moves, and for how long. */
const PLAYS = [
  [playFolders, 5600],
  [playIndex, 6000],
  [playFind, 6400],
] as const;
const LAST = PLAYS.length - 1;

/** Get started: the three steps, each with a moving picture. They play once by themselves, until the person takes over. */
export function Setup({ from, nextName, onBack, onNext }: { from: number; nextName: string; onBack(): void; onNext(): void }) {
  const { show } = useKeys();
  const { texts, ai } = useAppState();
  const list = steps(show("search"), texts !== null, ai !== null && texts !== null);
  const [index, setIndex] = useState(from);
  const still = useStandsStill();
  /** The last step gets its tick when its picture has ended. The others get theirs when the next one starts. */
  const [played, setPlayed] = useState(false);
  const ended = index === LAST && (played || still);
  const held = useRef(from > 0);
  const page = useRef<HTMLElement>(null);
  const heading = useRef<HTMLHeadingElement>(null);

  useEffect(() => heading.current?.focus(), []);

  useEffect(() => {
    if (still || !page.current) return undefined;
    const [play, length] = PLAYS[index]!;
    const motion = new Motion(page.current);
    play(motion);
    motion.move(".setup-step-shown circle", [{ strokeDashoffset: 100 }, { strokeDashoffset: 0 }], 0, length, "linear");
    const timer = setTimeout(() => {
      if (index === LAST) setPlayed(true);
      else if (!held.current) setIndex(index + 1);
    }, length);
    return () => {
      clearTimeout(timer);
      motion.stop();
    };
  }, [index, still]);

  const go = (step: number) => {
    held.current = true;
    setPlayed(false);
    if (step < 0) onBack();
    else if (step > LAST) onNext();
    else setIndex(step);
  };

  return (
    <main className="setup" ref={page}>
      <section>
        <h1 ref={heading} tabIndex={-1}>
          Ready in three steps
        </h1>
        <p className="setup-intro muted">You can change every choice later in Settings.</p>
        <ol>
          {list.map(({ title, detail }, step) => (
            <li key={title} aria-current={step === index ? "step" : undefined} className={step === index ? "setup-step-shown" : step < index ? "setup-step-done" : undefined}>
              <span className="setup-number" aria-hidden="true">
                {step < index || (step === index && ended) ? (
                  <Check />
                ) : (
                  <>
                    <svg viewBox="0 0 36 36">
                      <circle cx="18" cy="18" r="16.5" pathLength="100" />
                    </svg>
                    <b>{step + 1}</b>
                  </>
                )}
              </span>
              <h2>{title}</h2>
              <div className="setup-detail">
                <p className="muted">{detail}</p>
              </div>
            </li>
          ))}
        </ol>
      </section>
      <div key={index} className="setup-stage" aria-hidden="true">
        {list[index]!.picture}
      </div>
      <div className="setup-footer">
        <Button onClick={() => go(index - 1)}>Back</Button>
        <Button look="main" onClick={() => go(index + 1)}>
          {index === LAST ? nextName : "Continue"}
        </Button>
      </div>
    </main>
  );
}
