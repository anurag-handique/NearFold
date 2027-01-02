import { useState } from "react";
import { useSetting } from "../../app/context";
import { Line, Switch } from "../../shared/controls";
import { SETTINGS } from "../../shared/settings";

type HoursProps = { setting: "performance.quietHours" | "notify.quiet"; /** Before "from" and "until". */ name: string; usual: string; detail: string };

/** Hours of every day, with a switch. */
export function Hours({ setting, name, usual, detail }: HoursProps) {
  const { value, supported, set } = useSetting(setting);
  const { title } = SETTINGS[setting];
  // Kept while it is switched off, for as long as this page is open.
  const [hours, setHours] = useState(value === "off" ? usual : value);
  if (!supported) return null;
  const [start = "", end = ""] = hours.split("-");
  const on = value !== "off";
  const change = (next: string) => {
    setHours(next);
    // While a time is being typed it can be incomplete, and no time is meant if both are the same.
    const [from, to] = next.split("-");
    if (on && from && to && from !== to) set(next);
  };
  return (
    <Line setting={setting} title={title} detail={start === end ? "Choose two different times" : detail}>
      <span className="hours">
        <input type="time" aria-label={`${name} from`} value={start} onChange={(event) => change(`${event.target.value}-${end}`)} />
        to
        <input type="time" aria-label={`${name} until`} value={end} onChange={(event) => change(`${start}-${event.target.value}`)} />
      </span>
      <Switch
        label={title}
        value={on ? "on" : "off"}
        onChange={(next) => {
          const usable = start !== "" && end !== "" && start !== end;
          if (next === "on" && !usable) setHours(usual);
          set(next === "off" ? "off" : usable ? hours : usual);
        }}
      />
    </Line>
  );
}
