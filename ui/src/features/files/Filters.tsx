import {
  Calendar,
  CalendarClock,
  CalendarRange,
  ChevronDown,
  File,
  Files,
  FileSearch as FileSearchIcon,
  Folder,
  FolderPlus,
  Folders,
  HardDrive,
  LayoutGrid,
  Lightbulb,
  List,
  ListFilter,
  Rows4,
  SignalHigh,
  SignalLow,
  SignalMedium,
  SlidersHorizontal,
  X,
  type LucideIcon,
} from "lucide-react";
import { useState, type FormEvent } from "react";
import { useAppState, useSetting } from "../../app/context";
import type { Sort } from "../../bridge/types";
import { Button, Segments } from "../../shared/controls";
import { Dialog } from "../../shared/Dialog";
import { FILE_TYPES } from "../../shared/file-types";
import { MenuButton, type MenuGroups } from "../../shared/Menu";
import { lastPart } from "../../shared/paths";
import { useAddFolder } from "../use-add-folder";
import { MB, SIZES, dateRange, recentDates, sizeRange, usualOrder, type FileSearch, type Range } from "./query";

type FiltersProps = { search: FileSearch; onChange(change: Partial<FileSearch>): void };

const SORTS: readonly (readonly [Sort, string])[] = [
  ["relevance", "Best match"],
  ["name", "Name"],
  ["size", "Size"],
  ["modified", "Modified date"],
];

const PLACES = [
  ["names", "Names", File],
  ["inside", "Inside files", FileSearchIcon],
  ["meaning", "By meaning", Lightbulb],
] as const;

type RangeIcons = { any: LucideIcon; presets: readonly LucideIcon[]; custom: LucideIcon };
const SIZE_ICONS: RangeIcons = { any: HardDrive, presets: [SignalLow, SignalMedium, SignalHigh], custom: SlidersHorizontal };
const DATE_ICONS: RangeIcons = { any: Calendar, presets: [], custom: CalendarRange };

/** Only there when the text of documents can be searched. */
export function WhereToSearch({ search, onChange }: FiltersProps) {
  const { texts, meaning } = useAppState();
  if (!texts) return null;
  const byMeaning = Boolean(meaning?.on) || search.meaning;
  return (
    <Segments
      label="Search in"
      value={search.meaning ? "meaning" : search.inside ? "inside" : "names"}
      choices={PLACES.filter(([place]) => place !== "meaning" || byMeaning)}
      onChange={(value) => onChange({ inside: value === "inside", meaning: value === "meaning" })}
    />
  );
}

export function Filters({ search, onChange }: FiltersProps) {
  const { roots } = useAppState();
  const addFolder = useAddFolder();
  const [custom, setCustom] = useState<"size" | "date" | null>(null);
  const type = FILE_TYPES.find((each) => each.id === search.type);
  const root = roots.find((each) => each.id === search.rootId);

  const ranges = (name: "size" | "date", any: string, presets: readonly Range[], other: string, icons: RangeIcons): MenuGroups => {
    const chosen = search[name];
    const isPreset = presets.some((range) => range.label === chosen?.label);
    return [
      [
        { label: any, icon: icons.any, checked: chosen === null, onSelect: () => onChange({ [name]: null }) },
        ...presets.map((range, index) => ({
          label: range.label,
          icon: icons.presets[index] ?? CalendarClock,
          checked: range.label === chosen?.label,
          onSelect: () => onChange({ [name]: range }),
        })),
        { label: other, icon: icons.custom, checked: chosen !== null && !isPreset, onSelect: () => setCustom(name) },
      ],
    ];
  };

  return (
    <>
      <span className="filter-label small muted">
        <ListFilter className="icon" aria-hidden />
        Filter by
      </span>
      <Filter
        name="Type"
        icon={type?.icon ?? Files}
        any="Any type"
        chosen={type?.label}
        onClear={() => onChange({ type: null })}
        groups={[
          [{ label: "Any type", icon: Files, checked: !type, onSelect: () => onChange({ type: null }) }],
          FILE_TYPES.map(({ id, label, icon }) => ({
            label,
            icon,
            checked: id === search.type,
            onSelect: () => onChange({ type: id }),
          })),
        ]}
      />
      <Filter
        name="Size"
        icon={HardDrive}
        any="Any size"
        chosen={search.size?.label}
        onClear={() => onChange({ size: null })}
        groups={ranges("size", "Any size", SIZES, "Custom size…", SIZE_ICONS)}
      />
      <Filter
        name="Date"
        icon={Calendar}
        any="Any date"
        chosen={search.date?.label}
        onClear={() => onChange({ date: null })}
        groups={ranges("date", "Any date", recentDates(), "Custom dates…", DATE_ICONS)}
      />
      <Filter
        name="Folder"
        icon={Folder}
        any="All folders"
        chosen={root && lastPart(root.displayPath)}
        onClear={() => onChange({ rootId: null })}
        groups={[
          [{ label: "All folders", icon: Folders, checked: !root, onSelect: () => onChange({ rootId: null }) }],
          roots.map(({ id, displayPath, status }) => ({
            label: status === "unavailable" ? `${displayPath} (unavailable)` : displayPath,
            icon: Folder,
            checked: id === search.rootId,
            onSelect: () => onChange({ rootId: id }),
          })),
          [{ label: "Add folders…", icon: FolderPlus, onSelect: addFolder }],
        ]}
      />
      {custom === "size" && (
        <SizeDialog onClose={() => setCustom(null)} onApply={(size) => onChange({ size })} />
      )}
      {custom === "date" && (
        <DateDialog onClose={() => setCustom(null)} onApply={(date) => onChange({ date })} />
      )}
    </>
  );
}

const VIEWS = [
  ["list", List],
  ["compact", Rows4],
  ["grid", LayoutGrid],
] as const;

/** How the files are shown and grouped. The same choices as in Settings. */
export function ViewMenu() {
  const view = useSetting("files.view");
  const size = useSetting("files.pictureSize");
  const group = useSetting("files.group");
  const label = (setting: typeof view, value: string) => setting.choices.find(([choice]) => choice === value)?.[1] ?? "";
  if (!view.supported) return null;
  return (
    <MenuButton
      label="View"
      text="View"
      icon={ChevronDown}
      groups={[
        VIEWS.map(([value, icon]) => ({ label: label(view, value), icon, checked: view.value === value, onSelect: () => view.set(value) })),
        view.value === "grid" ? size.choices.map(([value, name]) => ({ label: `${name} pictures`, checked: size.value === value, onSelect: () => size.set(value) })) : [],
        group.choices.map(([value, name]) => ({ label: value === "none" ? "No groups" : `Group by ${name.toLowerCase()}`, checked: group.value === value, onSelect: () => group.set(value) })),
      ]}
    />
  );
}

export function SortMenu({ search, onChange }: FiltersProps) {
  const preferred = useSetting("search.sort").value as Sort;
  const order = search.order ?? usualOrder(preferred);
  const direction = (descending: boolean) => () => onChange({ order: { ...order, descending } });
  return (
    <MenuButton
      label="Sort by"
      text={SORTS.find(([sort]) => sort === order.sort)?.[1] ?? "Best match"}
      icon={ChevronDown}
      groups={[
        SORTS.map(([sort, label]) => ({
          label,
          checked: sort === order.sort,
          onSelect: () => onChange({ order: usualOrder(sort) }),
        })),
        order.sort === "relevance"
          ? []
          : [
              { label: "Ascending", checked: !order.descending, onSelect: direction(false) },
              { label: "Descending", checked: order.descending, onSelect: direction(true) },
            ],
      ]}
    />
  );
}

type FilterProps = {
  name: string;
  icon: LucideIcon;
  any: string;
  chosen: string | undefined;
  groups: MenuGroups;
  onClear(): void;
};

function Filter({ name, icon, any, chosen, groups, onClear }: FilterProps) {
  return (
    <span className={chosen ? "filter filter-on" : "filter"}>
      <MenuButton label={name} text={chosen ?? any} groups={groups} selected={Boolean(chosen)} about={icon} icon={ChevronDown} />
      {chosen && (
        <Button small icon={X} className="filter-clear" aria-label={`Clear ${name.toLowerCase()} filter`} onClick={onClear} />
      )}
    </span>
  );
}

type RangeDialogProps = { onClose(): void; onApply(range: Range): void };

function useRangeForm({ onClose, onApply }: RangeDialogProps, read: (from: string, to: string) => Range | string) {
  const [from, setFrom] = useState("");
  const [to, setTo] = useState("");
  const [problem, setProblem] = useState<string | null>(null);
  const onSubmit = (event: FormEvent) => {
    event.preventDefault();
    const range = read(from, to);
    if (typeof range === "string") {
      setProblem(range);
      return;
    }
    onApply(range);
    onClose();
  };
  return { from, setFrom, to, setTo, problem, onSubmit };
}

const bytes = (size: number | undefined) => (size === undefined ? undefined : Math.round(size * MB));

export function readSizes(from: string, to: string): Range | string {
  const [min, max] = [from, to].map((text) => (text.trim() === "" ? undefined : Number(text)));
  if (min === undefined && max === undefined) return "Enter at least one size.";
  if ([min, max].some((size) => size !== undefined && !(size >= 0))) return "Enter sizes as numbers, such as 2.5.";
  if (min !== undefined && max !== undefined && min > max) return "The first size must be the smaller one.";
  return sizeRange(bytes(min), bytes(max));
}

function startOfDay(text: string, daysLater: number): number {
  const [year = 0, month = 1, date = 1] = text.split("-").map(Number);
  return new Date(year, month - 1, date + daysLater).getTime();
}

/** Dates are whole days in the person's own time zone. */
export function readDates(from: string, to: string): Range | string {
  if (!from && !to) return "Enter at least one date.";
  if (from && to && from > to) return "The first date must be the earlier one.";
  return dateRange(from ? startOfDay(from, 0) : undefined, to ? startOfDay(to, 1) - 1 : undefined);
}

function SizeDialog(props: RangeDialogProps) {
  const form = useRangeForm(props, readSizes);
  return (
    <Dialog title="Custom size" onClose={props.onClose}>
      <form onSubmit={form.onSubmit}>
        <div className="fields">
          <label>
            From, in MB
            <input inputMode="decimal" value={form.from} onChange={(event) => form.setFrom(event.target.value)} />
          </label>
          <label>
            To, in MB
            <input inputMode="decimal" value={form.to} onChange={(event) => form.setTo(event.target.value)} />
          </label>
        </div>
        <RangeFooter problem={form.problem} onClose={props.onClose} />
      </form>
    </Dialog>
  );
}

function DateDialog(props: RangeDialogProps) {
  const form = useRangeForm(props, readDates);
  return (
    <Dialog title="Custom dates" onClose={props.onClose}>
      <form onSubmit={form.onSubmit}>
        <div className="fields">
          <label>
            Modified from
            <input type="date" value={form.from} onChange={(event) => form.setFrom(event.target.value)} />
          </label>
          <label>
            Modified up to
            <input type="date" value={form.to} onChange={(event) => form.setTo(event.target.value)} />
          </label>
        </div>
        <RangeFooter problem={form.problem} onClose={props.onClose} />
      </form>
    </Dialog>
  );
}

function RangeFooter({ problem, onClose }: { problem: string | null; onClose(): void }) {
  return (
    <>
      <p className="problem" role="alert">
        {problem}
      </p>
      <div className="dialog-footer">
        <Button onClick={onClose}>Cancel</Button>
        <Button look="main" type="submit">
          Apply filter
        </Button>
      </div>
    </>
  );
}
