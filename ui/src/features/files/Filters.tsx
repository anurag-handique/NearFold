import { ChevronDown, FolderPlus, X } from "lucide-react";
import { useState, type FormEvent } from "react";
import { useAppState, useSetting } from "../../app/context";
import type { Sort } from "../../bridge/types";
import { Button, Segments } from "../../shared/controls";
import { Dialog } from "../../shared/Dialog";
import { FILE_TYPES } from "../../shared/file-types";
import { MenuButton, type MenuGroups } from "../../shared/Menu";
import { lastPart } from "../../shared/paths";
import { useAddFolder } from "../use-add-folder";
import { MB, SIZES, recentDates, usualOrder, type FileSearch, type Range } from "./query";

type FiltersProps = { search: FileSearch; onChange(change: Partial<FileSearch>): void };

const SORTS: readonly (readonly [Sort, string])[] = [
  ["relevance", "Best match"],
  ["name", "Name"],
  ["size", "Size"],
  ["modified", "Modified date"],
];

const PLACES = [
  ["names", "Names"],
  ["inside", "Inside files"],
] as const;

/** Only there when the text of documents can be searched. */
export function WhereToSearch({ search, onChange }: FiltersProps) {
  const { texts } = useAppState();
  const contents = useSetting("search.contents").value === "on";
  if (!texts || !contents) return null;
  return (
    <Segments
      label="Search in"
      value={search.inside ? "inside" : "names"}
      choices={PLACES}
      onChange={(value) => onChange({ inside: value === "inside" })}
    />
  );
}

export function Filters({ search, onChange }: FiltersProps) {
  const { roots } = useAppState();
  const addFolder = useAddFolder();
  const [custom, setCustom] = useState<"size" | "date" | null>(null);
  const type = FILE_TYPES.find((each) => each.id === search.type);
  const root = roots.find((each) => each.id === search.rootId);

  const ranges = (name: "size" | "date", any: string, presets: readonly Range[], other: string): MenuGroups => {
    const chosen = search[name];
    const isPreset = presets.some((range) => range.label === chosen?.label);
    return [
      [
        { label: any, checked: chosen === null, onSelect: () => onChange({ [name]: null }) },
        ...presets.map((range) => ({
          label: range.label,
          checked: range.label === chosen?.label,
          onSelect: () => onChange({ [name]: range }),
        })),
        { label: other, checked: chosen !== null && !isPreset, onSelect: () => setCustom(name) },
      ],
    ];
  };

  return (
    <>
      <Filter
        name="Type"
        any="Any type"
        chosen={type?.label}
        onClear={() => onChange({ type: null })}
        groups={[
          [{ label: "Any type", checked: !type, onSelect: () => onChange({ type: null }) }],
          FILE_TYPES.map(({ id, label }) => ({
            label,
            checked: id === search.type,
            onSelect: () => onChange({ type: id }),
          })),
        ]}
      />
      <Filter
        name="Size"
        any="Any size"
        chosen={search.size?.label}
        onClear={() => onChange({ size: null })}
        groups={ranges("size", "Any size", SIZES, "Custom size…")}
      />
      <Filter
        name="Date"
        any="Any date"
        chosen={search.date?.label}
        onClear={() => onChange({ date: null })}
        groups={ranges("date", "Any date", recentDates(), "Custom dates…")}
      />
      <Filter
        name="Folder"
        any="All folders"
        chosen={root && lastPart(root.displayPath)}
        onClear={() => onChange({ rootId: null })}
        groups={[
          [{ label: "All folders", checked: !root, onSelect: () => onChange({ rootId: null }) }],
          roots.map(({ id, displayPath, status }) => ({
            label: status === "unavailable" ? `${displayPath} (not connected)` : displayPath,
            checked: id === search.rootId,
            onSelect: () => onChange({ rootId: id }),
          })),
          [{ label: "Add a folder…", icon: FolderPlus, onSelect: addFolder }],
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
  any: string;
  chosen: string | undefined;
  groups: MenuGroups;
  onClear(): void;
};

function Filter({ name, any, chosen, groups, onClear }: FilterProps) {
  return (
    <span className={chosen ? "filter filter-on" : "filter"}>
      <MenuButton label={name} text={chosen ?? any} groups={groups} selected={Boolean(chosen)} icon={ChevronDown} />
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

export function readSizes(from: string, to: string): Range | string {
  const [min, max] = [from, to].map((text) => (text.trim() === "" ? undefined : Number(text)));
  if (min === undefined && max === undefined) return "Enter at least one size.";
  if ([min, max].some((size) => size !== undefined && !(size >= 0))) return "Enter sizes as numbers, such as 2.5.";
  if (min !== undefined && max !== undefined && min > max) return "The first size must be the smaller one.";
  const label =
    min === undefined ? `Up to ${max} MB` : max === undefined ? `${min} MB or more` : `${min} to ${max} MB`;
  return {
    label,
    ...(min !== undefined && { min: Math.round(min * MB) }),
    ...(max !== undefined && { max: Math.round(max * MB) }),
  };
}

function startOfDay(text: string, daysLater: number): number {
  const [year = 0, month = 1, date = 1] = text.split("-").map(Number);
  return new Date(year, month - 1, date + daysLater).getTime();
}

/** Dates are whole days in the person's own time zone. */
export function readDates(from: string, to: string): Range | string {
  if (!from && !to) return "Enter at least one date.";
  if (from && to && from > to) return "The first date must be the earlier one.";
  const show = (text: string) =>
    new Intl.DateTimeFormat(undefined, { dateStyle: "medium" }).format(startOfDay(text, 0));
  const label = !from ? `Up to ${show(to)}` : !to ? `${show(from)} or later` : `${show(from)} to ${show(to)}`;
  return { label, ...(from && { min: startOfDay(from, 0) }), ...(to && { max: startOfDay(to, 1) - 1 }) };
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
