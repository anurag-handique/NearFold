import { Archive, Briefcase, Camera, Code, Folder, Heart, House, Music, Star, type LucideIcon } from "lucide-react";
import type { Root } from "../bridge/types";
import { ACCENTS } from "./theme";

export const FOLDER_ICONS: Readonly<Record<string, readonly [name: string, icon: LucideIcon]>> = {
  folder: ["Folder", Folder],
  star: ["Star", Star],
  work: ["Work", Briefcase],
  home: ["Home", House],
  camera: ["Photos", Camera],
  music: ["Music", Music],
  code: ["Code", Code],
  heart: ["Heart", Heart],
  archive: ["Archive", Archive],
};

export type Look = { colour: string; icon: string };
const NONE = "none";

/** "3:plum:star 5:clay:folder", by the number of the approved folder. */
export function readLooks(value: string): Map<number, Look> {
  const looks = new Map<number, Look>();
  for (const part of value === NONE ? [] : value.split(" ")) {
    const [id = "", colour = "", icon = ""] = part.split(":");
    if (colour in ACCENTS && icon in FOLDER_ICONS) looks.set(Number(id), { colour, icon });
  }
  return looks;
}

/** Folders that were removed are left out, so that the text does not grow. */
export function writeLooks(looks: ReadonlyMap<number, Look>, roots: readonly Root[]): string {
  const parts = roots.flatMap(({ id }) => {
    const look = looks.get(id);
    return look ? [`${id}:${look.colour}:${look.icon}`] : [];
  });
  return parts.join(" ") || NONE;
}

/** The approved folder that a path is in; the innermost, if one is inside another. */
export function rootOf(folder: string, roots: readonly Root[]): Root | undefined {
  return roots
    .filter(({ displayPath }) => {
      const path = displayPath.replace(/[\\/]+$/, "");
      return folder === displayPath || folder === path || (folder.startsWith(path) && /^[\\/]/.test(folder.slice(path.length)));
    })
    .toSorted((a, b) => b.displayPath.length - a.displayPath.length)[0];
}

export function FolderMark({ look, theme }: { look: Look; theme: string }) {
  const Icon = FOLDER_ICONS[look.icon]?.[1] ?? Folder;
  return <Icon className="icon folder-mark" data-accent={look.colour} data-theme={theme} aria-hidden />;
}
