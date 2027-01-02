import { useEffect, useRef, useState, type ReactNode } from "react";
import { useApp } from "../../app/context";
import type { Core } from "../../bridge/core";
import type { FileRow } from "../../bridge/types";
import { hasPicture } from "./view";

/** Scrolling passes many files. Only those that stay are worth drawing. */
const SETTLE_MS = 120;
/** About 20 MB at the usual size. */
const MOST_KEPT = 200;

/** Pictures that were drawn before, the one used last at the end. They live as long as the window. */
const kept = new WeakMap<Core, Map<string, ImageBitmap | null>>();

async function pictureOf(core: Core, file: FileRow, side: number): Promise<ImageBitmap | null> {
  const bytes = await core.getSmallPicture(file.id, side);
  return bytes.byteLength === 0 ? null : createImageBitmap(new Blob([bytes], { type: "image/jpeg" }));
}

type SmallPictureProps = {
  file: FileRow;
  /** Pixels on the longest side. */
  side: number;
  /** Shown until the picture is there, and when there is none. */
  children?: ReactNode;
};

/** A small picture of a photo or of the first page of a PDF. It is drawn on the PC and kept nowhere. */
export function SmallPicture({ file, side, children }: SmallPictureProps) {
  const { store } = useApp();
  const canvas = useRef<HTMLCanvasElement>(null);
  const key = `${file.id} ${side} ${file.modifiedMs} ${file.size}`;
  const [found, setFound] = useState<{ key: string; picture: ImageBitmap | null } | null>(null);
  const known = kept.get(store.core)?.get(key);
  const picture = known ?? (found?.key === key ? found.picture : null);
  const possible = hasPicture(file);
  useEffect(() => {
    if (!possible || kept.get(store.core)?.has(key)) return undefined;
    let current = true;
    const timer = setTimeout(() => {
      pictureOf(store.core, file, side)
        .catch(() => null)
        .then((drawn) => {
          const all = kept.get(store.core) ?? new Map<string, ImageBitmap | null>();
          kept.set(store.core, all.set(key, drawn));
          const oldest = all.keys().next().value;
          if (all.size > MOST_KEPT && oldest !== undefined) all.delete(oldest);
          if (current) setFound({ key, picture: drawn });
        });
    }, SETTLE_MS);
    return () => {
      current = false;
      clearTimeout(timer);
    };
    // oxlint-disable-next-line react/exhaustive-effect-dependencies, react-hooks/exhaustive-deps -- the key stands for the file as it is now
  }, [store, key, possible]);
  useEffect(() => {
    if (picture) canvas.current?.getContext("2d")?.drawImage(picture, 0, 0);
  }, [picture]);
  if (!picture) return children;
  // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- <img> would need an address, which the page is not allowed to make
  return <canvas ref={canvas} className="small-picture" width={picture.width} height={picture.height} role="img" aria-label={`Picture of ${file.name}`} />;
}
