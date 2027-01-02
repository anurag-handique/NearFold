/* oxlint-disable jsx-a11y/prefer-tag-over-role -- a menu has no HTML element of its own */
import { Check, ChevronRight, type LucideIcon } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import { Button } from "./controls";

export type MenuItem = {
  label: string;
  icon?: LucideIcon;
  /** Set for a choice, left out for an action. */
  checked?: boolean;
  keys?: string;
  onSelect?(): void;
  /** A menu of its own, beside this one. */
  more?: MenuGroups;
};
/** Groups are divided by a line. */
export type MenuGroups = readonly (readonly MenuItem[])[];

type MenuProps = {
  label: string;
  groups: MenuGroups;
  at: { left: number; top: number };
  onClose(): void;
  /** Opened by pointing at it: what the person types still goes where it went before. */
  hovered?: boolean;
  /** Where a press does not close the menu, as a selector. */
  keep?: string;
  /** Something was chosen in a menu beside another, which closes too. */
  onChosen?(): void;
};

const EDGE = 8;

export function Menu({ label, groups, at, onClose, hovered = false, keep, onChosen }: MenuProps) {
  const ref = useRef<HTMLDivElement>(null);
  const [place, setPlace] = useState(at);
  const [beside, setBeside] = useState<{ label: string; groups: MenuGroups; hovered: boolean; at: MenuProps["at"] } | null>(null);
  const openBeside = (item: MenuItem, button: HTMLElement, pointed: boolean) => {
    if (!item.more) return;
    const box = button.getBoundingClientRect();
    setBeside({ label: item.label, groups: item.more, hovered: pointed, at: { left: box.right + 2, top: box.top - 4 } });
  };
  const close = useRef(onClose);
  useEffect(() => {
    close.current = onClose;
  });

  // Keeps the whole menu inside the window.
  useLayoutEffect(() => {
    const box = ref.current?.getBoundingClientRect();
    if (!box) return;
    setPlace({
      left: Math.max(EDGE, Math.min(at.left, window.innerWidth - box.width - EDGE)),
      top: Math.max(EDGE, Math.min(at.top, window.innerHeight - box.height - EDGE)),
    });
  }, [at.left, at.top]);

  useEffect(() => {
    const menu = ref.current;
    const before = document.activeElement;
    const start = menu?.querySelector<HTMLElement>("[aria-checked=true]") ?? menu?.querySelector("button");
    if (!hovered) start?.focus();
    const leave = ({ target }: Event) => {
      if (target instanceof Element && (menu?.contains(target) || (keep && target.closest(keep)))) return;
      close.current();
    };
    const escape = (event: globalThis.KeyboardEvent) => hovered && event.key === "Escape" && close.current();
    const blur = () => close.current();
    document.addEventListener("pointerdown", leave, true);
    document.addEventListener("keydown", escape, true);
    window.addEventListener("blur", blur);
    window.addEventListener("resize", blur);
    return () => {
      document.removeEventListener("pointerdown", leave, true);
      document.removeEventListener("keydown", escape, true);
      window.removeEventListener("blur", blur);
      window.removeEventListener("resize", blur);
      const focusLost = document.activeElement === document.body || menu?.contains(document.activeElement);
      if (focusLost && before instanceof HTMLElement) before.focus();
    };
  }, [hovered, keep]);

  function onKeyDown(event: KeyboardEvent) {
    // Only its own lines: a menu beside it moves through its own.
    const items = [...(ref.current?.querySelectorAll<HTMLButtonElement>(":scope > .menu-group > button") ?? [])];
    const now = items.indexOf(document.activeElement as HTMLButtonElement);
    const move: Record<string, number> = {
      ArrowDown: (now + 1) % items.length,
      ArrowUp: (now - 1 + items.length) % items.length,
      Home: 0,
      End: items.length - 1,
    };
    const next = move[event.key];
    const item = groups.flat().find(({ label: text }) => text === items[now]?.dataset["label"]);
    if (next !== undefined) items[next]?.focus();
    else if (event.key === "ArrowRight" && item?.more && items[now]) openBeside(item, items[now], false);
    else if (event.key === "Escape" || event.key === "Tab" || (event.key === "ArrowLeft" && onChosen)) onClose();
    else return;
    event.preventDefault();
    event.stopPropagation();
  }

  // Choices with icons have a column for the tick before them, and every other line keeps to it.
  const ticks = groups.some((group) => group.some(({ icon, checked }) => icon && checked !== undefined));
  return (
    // Focus is always on an item. This only hears the keys that bubble up from them.
    <div ref={ref} className="menu" role="menu" tabIndex={-1} aria-label={label} style={place} onKeyDown={onKeyDown}>
      {groups
        .filter((group) => group.length > 0)
        .map((group) => (
          <div key={group[0]?.label} role="group" className="menu-group">
            {group.map((item) => {
              const { label: text, icon: Icon, checked, keys, onSelect, more } = item;
              return (
              <button
                key={text}
                type="button"
                role={checked === undefined ? "menuitem" : "menuitemradio"}
                aria-checked={checked}
                tabIndex={-1}
                data-label={text}
                aria-haspopup={more ? "menu" : undefined}
                aria-expanded={more ? beside?.label === text : undefined}
                onPointerEnter={(event) => {
                  if (event.pointerType !== "mouse") return;
                  if (more) openBeside(item, event.currentTarget, true);
                  else setBeside(null);
                }}
                onClick={(event) => {
                  if (more) return openBeside(item, event.currentTarget, false);
                  onClose();
                  onChosen?.();
                  onSelect?.();
                }}
              >
                {(ticks || !Icon) && <Check className="icon menu-check" aria-hidden />}
                {Icon && <Icon className="icon" aria-hidden />}
                <span>{text}</span>
                {keys && <span className="menu-keys">{keys}</span>}
                {more && <ChevronRight className="icon menu-more" aria-hidden />}
              </button>
              );
            })}
          </div>
        ))}
      {beside && (
        <Menu
          key={`${beside.label} ${beside.hovered}`}
          label={beside.label}
          groups={beside.groups}
          at={beside.at}
          hovered={beside.hovered}
          onClose={() => setBeside(null)}
          onChosen={() => {
            onClose();
            onChosen?.();
          }}
        />
      )}
    </div>
  );
}

type MenuButtonProps = {
  label: string;
  groups: MenuGroups;
  selected?: boolean;
  /** Looks like the links beside it. */
  link?: boolean;
  icon: LucideIcon;
  /** What the choice is about, shown before it. */
  about?: LucideIcon;
  /** The current choice, shown on the button. */
  text: string;
};

/** A small button that opens a menu under itself. */
export function MenuButton({ label, groups, selected, link = false, icon: Icon, about, text }: MenuButtonProps) {
  const button = useRef<HTMLButtonElement>(null);
  const wasOpen = useRef(false);
  const [at, setAt] = useState<MenuProps["at"] | null>(null);
  const open = () => {
    const box = button.current?.getBoundingClientRect();
    if (box) setAt({ left: box.left, top: box.bottom + 4 });
  };
  return (
    <>
      <Button
        ref={button}
        small={!link}
        look={link ? "link" : "normal"}
        icon={about}
        className={selected ? "button-selected" : undefined}
        aria-haspopup="menu"
        aria-expanded={at !== null}
        aria-label={text === label ? label : `${label}: ${text}`}
        onPointerDown={() => (wasOpen.current = at !== null)}
        onClick={() => {
          // Pressing the button has just closed the menu, so this click must not open it again.
          if (!wasOpen.current) open();
          wasOpen.current = false;
        }}
        onKeyDown={(event) => {
          if (event.key !== "ArrowDown") return;
          event.preventDefault();
          open();
        }}
      >
        {text}
        <Icon className="icon" aria-hidden />
      </Button>
      {at && <Menu label={label} groups={groups} at={at} onClose={() => setAt(null)} />}
    </>
  );
}
