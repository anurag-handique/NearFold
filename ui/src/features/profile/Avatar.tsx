import {
  Bike,
  Bird,
  BookOpen,
  Camera,
  Cat,
  Coffee,
  Dog,
  Fish,
  Flower2,
  Leaf,
  Mountain,
  Music,
  Rabbit,
  Rocket,
  Squirrel,
  Turtle,
  UserRound,
  type LucideIcon,
} from "lucide-react";
import { useEffect, useRef } from "react";
import type { Who } from "../../bridge/profile";
import { dotsOf } from "./photo";
import "./profile.css";

/** The ready-made pictures. The names are kept in the profile, so they must not change. */
export const ICONS: readonly (readonly [name: string, label: string, icon: LucideIcon])[] = [
  ["cat", "Cat", Cat],
  ["dog", "Dog", Dog],
  ["bird", "Bird", Bird],
  ["fish", "Fish", Fish],
  ["rabbit", "Rabbit", Rabbit],
  ["squirrel", "Squirrel", Squirrel],
  ["turtle", "Turtle", Turtle],
  ["leaf", "Leaf", Leaf],
  ["flower", "Flower", Flower2],
  ["mountain", "Mountain", Mountain],
  ["rocket", "Rocket", Rocket],
  ["bike", "Bicycle", Bike],
  ["music", "Music", Music],
  ["camera", "Camera", Camera],
  ["book", "Book", BookOpen],
  ["coffee", "Coffee", Coffee],
];
const TONES = ["accent", "success", "warning", "danger"] as const;

type AvatarProps = { who: Who; size?: "small" | "large" };

/** A photo, a ready-made picture or the first letter of the name. The name itself is always beside it or in a label. */
export function Avatar({ who: { name, picture }, size = "small" }: AvatarProps) {
  const at = picture?.kind === "icon" ? ICONS.findIndex(([icon]) => icon === picture.name) : -1;
  const Icon = ICONS[at]?.[2];
  return (
    <span className={`avatar avatar-${size}`} data-tone={TONES[Math.max(at, 0) % TONES.length]} aria-hidden>
      {picture?.kind === "photo" ? <Photo jpeg={picture.jpeg} /> : Icon ? <Icon /> : name.trim() ? firstLetter(name) : <UserRound />}
    </span>
  );
}

/** A whole sign, also in Hindi, where a letter and its vowel belong together. */
function firstLetter(name: string): string {
  const [first] = new Intl.Segmenter().segment(name.trim());
  return (first?.segment ?? "").toLocaleUpperCase();
}

/** Drawn rather than linked, because the page may load pictures only from the app itself. */
function Photo({ jpeg }: { jpeg: string }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    let current = true;
    dotsOf(jpeg).then(
      (dots) => {
        const canvas = ref.current;
        if (!current || !canvas) return;
        canvas.width = dots.width;
        canvas.height = dots.height;
        canvas.getContext("2d")?.drawImage(dots, 0, 0);
      },
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, [jpeg]);
  return <canvas ref={ref} />;
}
