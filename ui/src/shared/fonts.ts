/** Fonts that are often there. Only those that this PC has are offered; any other name can be typed. */
const COMMON = [
  "Aptos", "Arial", "Bahnschrift", "Calibri", "Cambria", "Candara", "Cantarell", "Comic Sans MS", "Constantia", "Corbel", "DejaVu Sans", "Ebrima", "Fira Sans", "Franklin Gothic Medium",
  "Gadugi", "Georgia", "Inter", "Lato", "Liberation Sans", "Lucida Sans Unicode", "Microsoft Sans Serif", "Nirmala UI", "Noto Sans", "Open Sans", "OpenDyslexic", "Palatino Linotype",
  "Roboto", "Segoe Print", "Segoe UI", "Segoe UI Variable Text", "Sitka Text", "Source Sans 3", "Sylfaen", "Tahoma", "Times New Roman", "Trebuchet MS", "Ubuntu", "Verdana",
];
const COMMON_CODE = [
  "Cascadia Code", "Cascadia Mono", "Consolas", "Courier New", "DejaVu Sans Mono", "Fira Code", "Hack", "IBM Plex Mono", "Inconsolata", "JetBrains Mono", "Liberation Mono", "Lucida Console",
  "Noto Sans Mono", "Roboto Mono", "Source Code Pro", "Ubuntu Mono",
];

/** The same as `is_font` in crates/core/src/settings.rs: nothing that could end the name in a style. */
export const isFontName = (name: string) => /^[\p{L}\p{N}][\p{L}\p{N} ._-]{0,63}$/u.test(name) && !name.endsWith(" ");

const SAMPLE = "mmmmwwwwlliiWQ@0189";

/** Whether text in this font is another width than in the fonts that would stand in for it. */
export function isInstalled(name: string): boolean {
  const pen = document.createElement("canvas").getContext("2d");
  if (!pen || !isFontName(name)) return false;
  return ["monospace", "serif", "sans-serif"].some((other) => {
    pen.font = `72px ${other}`;
    const without = pen.measureText(SAMPLE).width;
    pen.font = `72px "${name}", ${other}`;
    return pen.measureText(SAMPLE).width !== without;
  });
}

export const installedFonts = (code: boolean): string[] => (code ? COMMON_CODE : COMMON).filter(isInstalled);
