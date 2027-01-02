import { ChevronDown, ChevronUp, GripVertical } from "lucide-react";
import { useRef, useState, type PointerEvent } from "react";
import { readOrder, writeOrder, type Arranged } from "./arrange";
import { Button } from "./controls";

type ArrangeProps<Id extends string> = {
  label: string;
  value: string;
  usual: readonly Id[];
  names: Readonly<Record<Id, string>>;
  /** Left out of the list: what this version of the app does not have. */
  without?: readonly Id[];
  onChange(value: string): void;
};

/** A list to tick, and to put in order with the arrows or by dragging the grip. */
export function Arrange<Id extends string>({ label, value, usual, names, without = [], onChange }: ArrangeProps<Id>) {
  const stored = readOrder(value, usual);
  const [moving, setMoving] = useState<{ id: Id; list: Arranged<Id>[] } | null>(null);
  const box = useRef<HTMLUListElement>(null);
  const list = moving?.list ?? stored;
  const seen = list.filter(({ id }) => !without.includes(id));
  const save = (next: readonly Arranged<Id>[]) => onChange(writeOrder(next, usual));
  /** Puts `id` where `target` is now. */
  const moved = (from: Arranged<Id>[], id: Id, target: Id | undefined) => {
    const item = from.find((each) => each.id === id);
    const to = from.findIndex((each) => each.id === target);
    if (!item || to < 0 || id === target) return from;
    const rest = from.filter((each) => each.id !== id);
    rest.splice(to, 0, item);
    return rest;
  };
  const drag = (event: PointerEvent) => {
    if (!moving) return;
    const rows = [...(box.current?.children ?? [])].map((row) => row.getBoundingClientRect());
    const at = rows.findIndex((row) => event.clientY >= row.top && event.clientY < row.bottom);
    if (at >= 0) setMoving({ ...moving, list: moved(moving.list, moving.id, seen[at]?.id) });
  };
  return (
    <ul ref={box} className="arrange" aria-label={label}>
      {seen.map(({ id, shown }, at) => (
        <li key={id} data-dragged={moving?.id === id || undefined}>
          <span
            className="arrange-grip"
            aria-hidden
            onPointerDown={(event) => {
              event.currentTarget.setPointerCapture(event.pointerId);
              setMoving({ id, list: stored });
            }}
            onPointerMove={drag}
            onPointerUp={() => {
              if (moving) save(moving.list);
              setMoving(null);
            }}
            onPointerCancel={() => setMoving(null)}
          >
            <GripVertical className="icon" />
          </span>
          <label>
            <input type="checkbox" checked={shown} onChange={() => save(stored.map((each) => (each.id === id ? { id, shown: !shown } : each)))} />
            {names[id]}
          </label>
          <Button look="icon" icon={ChevronUp} aria-label={`Move ${names[id]} up`} disabled={at === 0} onClick={() => save(moved(stored, id, seen[at - 1]?.id))} />
          <Button look="icon" icon={ChevronDown} aria-label={`Move ${names[id]} down`} disabled={at === seen.length - 1} onClick={() => save(moved(stored, id, seen[at + 1]?.id))} />
        </li>
      ))}
    </ul>
  );
}
