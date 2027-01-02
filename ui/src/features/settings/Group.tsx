import { RotateCcw } from "lucide-react";
import { useAppState, useSetting } from "../../app/context";
import { Button, Line, Panel, Segments, Select, Switch } from "../../shared/controls";
import { SETTINGS, isSupported, settingText, type SettingKey } from "../../shared/settings";

type SettingLineProps = {
  setting: SettingKey;
  detail?: string;
  control: "switch" | "segments" | "select";
};

/** Marks a setting that was changed, and puts it back. */
export function PutBack({ setting }: { setting: SettingKey }) {
  const { value, set } = useSetting(setting);
  const { title, fallback } = SETTINGS[setting];
  if (value === fallback) return null;
  const words = `Put back: ${title}`;
  return <Button look="icon" className="put-back" icon={RotateCcw} aria-label={words} title={`Changed. Put back to “${settingText(setting, fallback)[1]}”`} onClick={() => set(fallback)} />;
}

/** Shows nothing while the core does not support the setting. */
export function SettingLine({ setting, detail, control }: SettingLineProps) {
  const { title } = SETTINGS[setting];
  const { value, supported, choices, set } = useSetting(setting);
  if (!supported) return null;
  const props = { label: title, value, choices, onChange: set };
  return (
    <Line title={title} detail={detail} setting={setting}>
      <PutBack setting={setting} />
      {control === "switch" && <Switch {...props} />}
      {control === "segments" && <Segments {...props} />}
      {control === "select" && <Select {...props} />}
    </Line>
  );
}

/** A titled panel that disappears when none of its settings are supported. */
export function Group({ title, lines }: { title: string; lines: readonly SettingLineProps[] }) {
  const { settings } = useAppState();
  const shown = lines.filter(({ setting }) => isSupported(settings, setting));
  if (shown.length === 0) return null;
  return (
    <section className="group">
      <h2>{title}</h2>
      <Panel>
        {shown.map((line) => (
          <SettingLine key={line.setting} {...line} />
        ))}
      </Panel>
    </section>
  );
}
