type ThemeRoot = { dataset: { theme?: string } };
type DarkQuery = {
  matches: boolean;
  addEventListener(type: "change", listener: (event: { matches: boolean }) => void): void;
};

/** Uses the light or dark theme chosen in the system, now and whenever it changes. */
export function followSystemTheme(root: ThemeRoot, dark: DarkQuery): void {
  const apply = ({ matches }: { matches: boolean }) => {
    root.dataset.theme = matches ? "dark" : "light";
  };
  apply(dark);
  dark.addEventListener("change", apply);
}
