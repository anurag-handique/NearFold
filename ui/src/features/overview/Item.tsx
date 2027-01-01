import type { LucideIcon } from "lucide-react";
import type { ReactNode } from "react";

type ItemProps = { icon: LucideIcon; title: string; detail: string; label: string; /** Shown when the pointer rests on it. */ hint?: string; onClick(): void; children: ReactNode };

/** A line of a list that is one button. */
export function Item({ icon: Icon, title, detail, label, hint, onClick, children }: ItemProps) {
  return (
    <button type="button" className="line item" aria-label={label} title={hint} onClick={onClick}>
      <Icon className="icon icon-large" aria-hidden />
      <span className="line-text">
        <span className="path">{title}</span>
        <span className="small muted path">{detail}</span>
      </span>
      {children}
    </button>
  );
}
