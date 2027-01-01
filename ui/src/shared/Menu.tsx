/* oxlint-disable jsx-a11y/prefer-tag-over-role -- a menu has no HTML element of its own */
import { Check, type LucideIcon } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import { Button } from "./controls";

export type MenuItem = {
  label: string;
  icon?: LucideIcon;
  /** Set for a choice, left out for an action. */
  checked?: boolean;
  keys?: string;
  onSelect(): void;
};
/** Groups are divided by a line. */
export type MenuGroups = readonly (readonly MenuItem[])[];

type MenuProps = {
  label: string;
  groups: MenuGroups;
  at: { left: number; top: number };
  onClose(): void;
};

const EDGE = 8;

export function Menu({ label, groups, at, onClose }: MenuProps) {
  const ref = useRef<HTMLDivElement>(null);
  const [place, setPlace] = useState(at);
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
    start?.focus();
    const leave = (event: Event) => {
      if (!(event.target instanceof Node && menu?.contains(event.target))) close.current();
    };
    const blur = () => close.current();
    document.addEventListener("pointerdown", leave, true);
    window.addEventListener("blur", blur);
    window.addEventListener("resize", blur);
    return () => {
      document.removeEventListener("pointerdown", leave, true);
      window.removeEventListener("blur", blur);
      window.removeEventListener("resize", blur);
      const focusLost = document.activeElement === document.body || menu?.contains(document.activeElement);
      if (focusLost && before instanceof HTMLElement) before.focus();
    };
  }, []);

  function onKeyDown(event: KeyboardEvent) {
    const items = [...(ref.current?.querySelectorAll("button") ?? [])];
    const now = items.indexOf(document.activeElement as HTMLButtonElement);
    const move: Record<string, number> = {
      ArrowDown: (now + 1) % items.length,
      ArrowUp: (now - 1 + items.length) % items.length,
      Home: 0,
      End: items.length - 1,
    };
    const next = move[event.key];
    if (next !== undefined) items[next]?.focus();
    else if (event.key === "Escape" || event.key === "Tab") onClose();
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
            {group.map(({ label: text, icon: Icon, checked, keys, onSelect }) => (
              <button
                key={text}
                type="button"
                role={checked === undefined ? "menuitem" : "menuitemradio"}
                aria-checked={checked}
                tabIndex={-1}
                onClick={() => {
                  onClose();
                  onSelect();
                }}
              >
                {(ticks || !Icon) && <Check className="icon menu-check" aria-hidden />}
                {Icon && <Icon className="icon" aria-hidden />}
                <span>{text}</span>
                {keys && <span className="menu-keys">{keys}</span>}
              </button>
            ))}
          </div>
        ))}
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
