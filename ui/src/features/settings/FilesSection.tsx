import { useSetting } from "../../app/context";
import { Arrange } from "../../shared/ArrangeList";
import { Button, Line, Panel } from "../../shared/controls";
import { COLUMNS, FILE_MENU, WIDTHS, columnsSetting, columnsText } from "../files/view";
import { Group } from "./Group";
import { Order } from "./Layout";

const COLUMN_NAMES = { folder: "Folder", type: "Type", size: "Size", modified: "Modified" };
const MENU_NAMES = { open: "Open", reveal: "Show in folder", copy: "Copy path", groups: "Tags, collections and note", details: "Details" };

export function FilesSection() {
  const pictures = useSetting("files.view").value === "grid";
  return (
    <>
      <Group
        title="The list"
        lines={[
          { setting: "files.view", control: "segments" },
          { setting: "files.pictureSize", detail: pictures ? "Photos and PDFs. Other files show their icon." : "For files shown as pictures", control: "segments" },
          { setting: "files.group", control: "segments" },
          { setting: "files.sortByFolder", detail: "When you filter by a folder. Switching this off forgets them.", control: "switch" },
        ]}
      />
      <Order
        setting="files.columns"
        detail="The name is always first. Drag the edges of the headings in Files to change the widths."
        render={({ value, onChange, ...props }) => (
          <Arrange {...props} value={columnsText(value)} usual={COLUMNS} names={COLUMN_NAMES} onChange={(text) => onChange(columnsSetting(text))} />
        )}
      />
      <UsualWidths />
      <Group
        title="Several lists"
        lines={[
          { setting: "files.tabs", detail: "Ctrl+T opens a tab and Ctrl+W closes it, unless you changed the shortcuts", control: "select" },
          { setting: "files.split", detail: "The details then open over the list", control: "switch" },
        ]}
      />
      <Group
        title="Previews"
        lines={[
          { setting: "preview.pictures", detail: "Drawn on this PC and not stored. Files that are only in the cloud are left out.", control: "switch" },
          { setting: "preview.text", detail: "Space also shows and hides the details of a file", control: "segments" },
          { setting: "preview.textSize", control: "segments" },
          { setting: "preview.most", detail: "You can still show one with a click", control: "select" },
        ]}
      />
      <Order setting="files.menu" detail="With nothing ticked, no menu opens." render={(props) => <Arrange {...props} usual={FILE_MENU} names={MENU_NAMES} />} />
    </>
  );
}

/** Only there once a width was changed. */
function UsualWidths() {
  const { value, set } = useSetting("files.columnWidths");
  if (value === WIDTHS.usual) return null;
  return (
    <section className="group">
      <Panel>
        <Line title="Widths of the columns" detail="You changed them">
          <Button small onClick={() => set(WIDTHS.usual)}>
            Usual widths
          </Button>
        </Line>
      </Panel>
    </section>
  );
}
