import { Palette } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useChosenTheme } from "../../app/appearance";
import { useAppState, useSetting } from "../../app/context";
import { Button, Line, Panel, Segments, Select } from "../../shared/controls";
import { isSupported, SETTINGS } from "../../shared/settings";
import { ACCENTS, isHex, mix, readCustom, THEMES, USUAL_CUSTOM, writeCustom, type Base, type Custom } from "../../shared/theme";
import { Group, SettingLine } from "./Settings";

export function Appearance() {
  const { settings } = useAppState();
  const own = useChosenTheme().palette === "custom";
  return (
    <>
      {isSupported(settings, "appearance.theme") && <ThemeChoice />}
      {own && isSupported(settings, "appearance.customTheme") && <OwnTheme />}
      <section className="group">
        <h2>Colour and size</h2>
        <Panel>
          {isSupported(settings, "appearance.accent") && <AccentChoice />}
          <SettingLine setting="appearance.density" detail="Compact fits more files on screen" control="segments" />
          <SettingLine setting="appearance.textSize" control="segments" />
        </Panel>
      </section>
      <Group
        title="Layout"
        lines={[
          { setting: "appearance.detailsPane", control: "switch" },
          { setting: "appearance.sidebar", control: "segments" },
          { setting: "appearance.reduceMotion", control: "select" },
        ]}
      />
    </>
  );
}

/** The colours a small picture needs, for a ready theme or the person's own. */
function usePicture() {
  const custom = readCustom(useSetting("appearance.customTheme").value) ?? USUAL_CUSTOM.light;
  const accent = useSetting("appearance.accent").value;
  return (id: string) => {
    const ready = THEMES.find((each) => each.id === id);
    if (ready) return { base: ready.base, ...ready.picture };
    const { base, window, surface, border } = custom;
    return { base, rail: window, page: surface, line: border, accent: isHex(accent) ? accent : (ACCENTS[accent] ?? "#2b5f8f") };
  };
}

function ThemePicture({ themes }: { themes: readonly string[] }) {
  const picture = usePicture();
  return (
    <span className="theme-picture" aria-hidden>
      {themes.map((id, at) => {
        const { base, rail, page, line, accent } = picture(id);
        const colours = { "--picture-rail": rail, "--picture-page": page, "--picture-line": line, "--picture-accent": accent };
        return (
          <span key={`${id}-${at}`} className={`theme-half theme-${base}`} style={colours as React.CSSProperties}>
            <span className="theme-rail">
              <i />
              <i />
              <i />
            </span>
            <span className="theme-page">
              <i />
              <i />
              <i />
              <i />
            </span>
          </span>
        );
      })}
    </span>
  );
}

function ThemeChoice() {
  const { value, choices, set } = useSetting("appearance.theme");
  const day = useSetting("appearance.dayTheme");
  const night = useSetting("appearance.nightTheme");
  const both = value === "system" || value === "times";
  return (
    <>
      <fieldset className="group themes">
        <legend>Theme</legend>
        {choices.map(([choice, label]) => (
          <label key={choice}>
            <ThemePicture themes={choice === "system" || choice === "times" ? [day.value, night.value] : [choice]} />
            <span className="theme-name">
              <input type="radio" name="theme" className="radio" checked={choice === value} onChange={() => set(choice)} />
              {label}
            </span>
          </label>
        ))}
      </fieldset>
      {both && day.supported && night.supported && (
        <section className="group">
          <h2>{value === "system" ? "When the system is light or dark" : "By day and by night"}</h2>
          <Panel>
            {[day, night].map((each, at) => {
              const title = value === "times" ? SETTINGS[at === 0 ? "appearance.dayTheme" : "appearance.nightTheme"].title : at === 0 ? "Theme when light" : "Theme when dark";
              return (
                <Line key={title} title={title}>
                  <Select label={title} value={each.value} choices={each.choices} onChange={each.set} />
                </Line>
              );
            })}
            {value === "times" && <DayHours />}
          </Panel>
        </section>
      )}
    </>
  );
}

/** State for what is being typed or picked, which gives way when the setting itself changes. */
function useFollowing(value: string) {
  const [shown, setShown] = useState(value);
  const [seen, setSeen] = useState(value);
  if (seen !== value) {
    setSeen(value);
    setShown(value);
  }
  return [shown, setShown] as const;
}

function DayHours() {
  const { value, supported, set } = useSetting("appearance.dayHours");
  const [hours, setHours] = useFollowing(value);
  const [start = "", end = ""] = hours.split("-");
  const change = (next: string) => {
    setHours(next);
    // While a time is being typed it can be incomplete.
    const [from, to] = next.split("-");
    if (from && to && from !== to) set(next);
  };
  if (!supported) return null;
  return (
    <Line title={SETTINGS["appearance.dayHours"].title} detail={start === end ? "Choose two different times" : "The theme by night is used outside these times"}>
      <span className="hours">
        <input type="time" aria-label="Day starts" value={start} onChange={(event) => change(`${event.target.value}-${end}`)} />
        to
        <input type="time" aria-label="Day ends" value={end} onChange={(event) => change(`${start}-${event.target.value}`)} />
      </span>
    </Line>
  );
}

/** A colour that follows the picker at once and is saved when it rests, because a drag gives many colours a second. */
function ColourInput({ label, value, onChange }: { label: string; value: string; onChange(colour: string): void }) {
  const [shown, setShown] = useFollowing(value);
  const waiting = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => () => clearTimeout(waiting.current), []);
  return (
    <input
      type="color"
      className="colour"
      aria-label={label}
      title={label}
      value={shown}
      onChange={(event) => {
        const next = event.target.value.toLowerCase();
        setShown(next);
        clearTimeout(waiting.current);
        waiting.current = setTimeout(() => onChange(next), 120);
      }}
    />
  );
}

const PARTS = [
  ["window", "Background"],
  ["surface", "Panels"],
  ["text", "Text"],
  ["border", "Lines"],
  ["selection", "Selected row"],
] as const;

function OwnTheme() {
  const { value, set } = useSetting("appearance.customTheme");
  const { base } = useChosenTheme();
  const custom: Custom = readCustom(value) ?? USUAL_CUSTOM[base];
  const change = (part: Partial<Custom>) => set(writeCustom({ ...custom, ...part }));
  const title = "Light or dark";
  return (
    <section className="group">
      <h2>My own theme</h2>
      <Panel>
        <Line title={title} detail="Changing this starts again from the usual colours">
          <Segments
            label={title}
            value={custom.base}
            choices={[
              ["light", "Light"],
              ["dark", "Dark"],
            ]}
            onChange={(next) => set(writeCustom(USUAL_CUSTOM[next as Base]))}
          />
        </Line>
        {PARTS.map(([part, label]) => (
          <Line key={part} title={label}>
            <ColourInput label={label} value={custom[part]} onChange={(colour) => change({ [part]: colour })} />
          </Line>
        ))}
      </Panel>
      <p className="small muted">
        A colour that would make text hard to read is made lighter or darker. To use this theme on another PC, export your settings in Privacy and data.
      </p>
    </section>
  );
}

function AccentChoice() {
  const { value, choices, set } = useSetting("appearance.accent");
  const { base, palette } = useChosenTheme();
  const theme = useSetting("appearance.theme");
  const own = useSetting("appearance.customTheme");
  const fixed = palette.startsWith("contrast");
  const makeOwn = () => {
    const computed = getComputedStyle(document.documentElement);
    const get = (name: string, otherwise: string) => {
      const colour = computed.getPropertyValue(name).trim();
      return isHex(colour) ? colour : otherwise;
    };
    const usual = USUAL_CUSTOM[base];
    const surface = get("--surface", usual.surface);
    own.set(
      writeCustom({
        base,
        window: get("--window", usual.window),
        surface,
        text: get("--text", usual.text),
        border: get("--border", usual.border),
        selection: get("--accent-soft", mix(get("--accent", usual.text), surface, 0.18)),
      }),
    );
    theme.set("custom");
  };
  return (
    <>
      <Line title="Accent colour" detail={fixed ? "High contrast themes use their own" : undefined}>
        <span className="muted" aria-hidden>
          {choices.find(([choice]) => choice === value)?.[1] ?? "My colour"}
        </span>
        <div className="accents" role="radiogroup" aria-label="Accent colour">
          {choices.map(([choice, label]) => (
            // The attributes give each circle the colour it stands for.
            <input
              key={choice}
              type="radio"
              name="accent"
              data-accent={choice}
              data-theme={base}
              aria-label={label}
              title={label}
              checked={choice === value}
              onChange={() => set(choice)}
            />
          ))}
        </div>
        <ColourInput label="Any accent colour" value={isHex(value) ? value : (ACCENTS[value] ?? "#2b5f8f")} onChange={set} />
      </Line>
      {own.supported && palette !== "custom" && (
        <Line title="Your own theme" detail="Starts with the colours you see now">
          <Button small icon={Palette} onClick={makeOwn}>
            Make my own
          </Button>
        </Line>
      )}
    </>
  );
}
