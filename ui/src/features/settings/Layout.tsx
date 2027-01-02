import { useAppState, useSetting } from "../../app/context";
import { hasTitleBar } from "../../app/TitleBar";
import { useScreens } from "../../app/Frame";
import { Arrange } from "../../shared/ArrangeList";
import { OVERVIEW_PARTS, RAIL_ITEMS, TOOLBAR_ITEMS } from "../../shared/arrange";
import { Panel } from "../../shared/controls";
import { SETTINGS, type SettingKey } from "../../shared/settings";
import { Group } from "./Group";

const RAIL_NAMES = { overview: "Overview", files: "Files", ask: "Ask", storage: "Storage", organise: "Organise", activity: "Activity", privacy: "Privacy", collections: "Collections", knowledge: "Knowledge" };
const TOOLBAR_NAMES = { scan: "Scan now", rail: "Size of the navigation", pane: "Details pane", actions: "Quick actions", theme: "Light or dark", alerts: "Alerts" };
const PART_NAMES = { space: "Space used", ask: "Ask a question", pies: "Charts", dates: "Coming up", suggested: "Worth a look", recent: "Recent files" };

export function Layout() {
  const { ai } = useAppState();
  const screens = useScreens().map(([id]) => id as string);
  return (
    <>
      <Group
        title="Panels"
        lines={[
          { setting: "appearance.sidebar", control: "segments" },
          { setting: "appearance.railSide", control: "segments" },
          { setting: "appearance.detailsPane", control: "switch" },
          { setting: "appearance.detailsPlace", control: "segments" },
          { setting: "appearance.statusBar", detail: "Without it, downloads and the lock button are not shown there", control: "switch" },
        ]}
      />
      <Order
        setting="appearance.railItems"
        detail="A hidden screen still opens from Quick actions, the Go menu and its shortcut. Settings always stays."
        render={(props) => <Arrange {...props} usual={RAIL_ITEMS} names={RAIL_NAMES} without={RAIL_ITEMS.filter((id) => !screens.includes(id))} />}
      />
      <Order setting="appearance.overviewParts" render={(props) => <Arrange {...props} usual={OVERVIEW_PARTS} names={PART_NAMES} without={ai ? [] : ["ask"]} />} />
      {hasTitleBar() && <Order setting="appearance.toolbar" detail="Settings and your profile always stay." render={(props) => <Arrange {...props} usual={TOOLBAR_ITEMS} names={TOOLBAR_NAMES} />} />}
    </>
  );
}

export type OrderProps = { setting: SettingKey; detail?: string; render(props: { label: string; value: string; onChange(value: string): void }): React.ReactNode };

export function Order({ setting, detail, render }: OrderProps) {
  const { value, supported, set } = useSetting(setting);
  const { title } = SETTINGS[setting];
  if (!supported) return null;
  return (
    <section className="group" data-setting={setting}>
      <h2>{title}</h2>
      <Panel>{render({ label: title, value, onChange: set })}</Panel>
      <p className="small muted">{`Untick what you do not want. Drag, or use the arrows, to change the order.${detail ? ` ${detail}` : ""}`}</p>
    </section>
  );
}
