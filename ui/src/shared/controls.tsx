import { ChevronDown, CircleCheck, TriangleAlert, type LucideIcon } from "lucide-react";
import { useId, type ButtonHTMLAttributes, type ReactNode, type Ref } from "react";

type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & {
  look?: "normal" | "main" | "danger" | "link" | "icon";
  small?: boolean;
  icon?: LucideIcon | undefined;
  /** The click is still being worked on: a spinner takes the place of the icon. */
  busy?: boolean;
  ref?: Ref<HTMLButtonElement>;
};

export function Button({ look = "normal", small, icon: Icon, busy, children, className, ...rest }: ButtonProps) {
  const classes = ["button", `button-${look}`, small && "button-small", className].filter(Boolean);
  return (
    <button type="button" className={classes.join(" ")} aria-busy={busy || undefined} {...rest}>
      {busy ? <Spinner /> : Icon && <Icon className="icon" aria-hidden />}
      {children}
    </button>
  );
}

/** A ring of dots whose bright one goes round in steps, as in old Windows. */
export function Spinner() {
  return (
    <svg className="icon spinner" viewBox="0 0 16 16" aria-hidden>
      {Array.from({ length: 8 }, (_, dot) => (
        <circle key={dot} cx="8" cy="2" r="1.5" opacity={(dot + 1) / 8} transform={`rotate(${dot * 45} 8 8)`} />
      ))}
    </svg>
  );
}

/** A bordered panel. With a title it becomes a named region. */
export function Panel({ title, action, children }: { title?: string; action?: ReactNode; children: ReactNode }) {
  const id = useId();
  return (
    <section className="panel" aria-labelledby={title && id}>
      {title && (
        <header className="panel-header">
          <h2 id={id}>{title}</h2>
          {action}
        </header>
      )}
      {children}
    </section>
  );
}

type LineProps = { icon?: LucideIcon; /** In place of an icon. */ mark?: ReactNode; title: ReactNode; detail?: ReactNode; /** The setting it changes, so that a search can lead to it. */ setting?: string; children?: ReactNode };

/** One line in a panel: an icon, a title with a smaller line under it, then a status or control. */
export function Line({ icon: Icon, mark, title, detail, setting, children }: LineProps) {
  return (
    <div className="line" data-setting={setting}>
      {Icon ? <Icon className="icon icon-large" aria-hidden /> : mark}
      <div className="line-text">
        <div>{title}</div>
        {detail && <p className="small muted">{detail}</p>}
      </div>
      {children}
    </div>
  );
}

/** Status always has an icon or words, never colour alone. */
export function Status({ tone, children }: { tone: "good" | "warning" | "busy" | "plain"; children: ReactNode }) {
  return (
    <span className={`status status-${tone}`}>
      {tone === "good" && <CircleCheck className="icon" aria-hidden />}
      {tone === "warning" && <TriangleAlert className="icon" aria-hidden />}
      {children}
    </span>
  );
}

type ProgressProps = { label: string; paused: boolean; share?: number | undefined };

/** The total is not known during a scan. Without a share this shows only that work goes on. */
/** With `figure`, such as "40%", it is written at the end of the bar. */
export function Progress({ label, paused, share, figure }: ProgressProps & { figure?: string | undefined }) {
  const percent = share === undefined ? undefined : Math.floor(Math.min(share, 1) * 100);
  const bar = (
    <div
      className="progress"
      // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- <progress> cannot be styled this way
      role="progressbar"
      aria-label={label}
      aria-valuenow={percent}
      data-paused={paused || undefined}
    >
      {percent === undefined ? (
        <div className="progress-part" />
      ) : (
        // Moved, not resized: the graphics card can glide a move between two reports without laying the page out.
        <div className="progress-share" style={{ transform: `translateX(${Math.min(share ?? 0, 1) * 100 - 100}%)` }} />
      )}
    </div>
  );
  if (!figure) return bar;
  return (
    <div className="progress-row">
      {bar}
      {/* The bar says it to a screen reader already. */}
      <span aria-hidden>{figure}</span>
    </div>
  );
}

type Choice = { label: string; value: string; onChange(value: string): void };
type Choices = Choice & { choices: readonly (readonly [value: string, label: string, icon?: LucideIcon])[] };

export function Switch({ label, value, onChange }: Choice) {
  return (
    <input
      type="checkbox"
      // oxlint-disable-next-line jsx-a11y/role-has-required-aria-props -- `checked` already says it
      role="switch"
      className="switch"
      aria-label={label}
      checked={value === "on"}
      onChange={(event) => onChange(event.target.checked ? "on" : "off")}
    />
  );
}

export function Segments({ label, value, choices, onChange }: Choices) {
  const name = useId();
  return (
    <div className="segments" role="radiogroup" aria-label={label}>
      {choices.map(([choice, text, Icon]) => (
        <label key={choice}>
          <input
            type="radio"
            name={name}
            value={choice}
            checked={choice === value}
            onChange={() => onChange(choice)}
          />
          <span>
            {Icon && <Icon className="icon" aria-hidden />}
            {text}
          </span>
        </label>
      ))}
    </div>
  );
}

export function Select({ label, value, choices, onChange }: Choices) {
  return (
    <span className="select">
      <select aria-label={label} value={value} onChange={(event) => onChange(event.target.value)}>
        {choices.map(([choice, text]) => (
          <option key={choice} value={choice}>
            {text}
          </option>
        ))}
      </select>
      <ChevronDown className="icon" aria-hidden />
    </span>
  );
}

type MessageProps = {
  icon: LucideIcon;
  tone?: "plain" | "warning" | "danger";
  title: string;
  text: string;
  /** Nothing else is on the screen, so the title is the page's own heading. */
  alone?: boolean;
  children?: ReactNode;
};

/** A whole-area message for empty, denied, disconnected and failed states. */
export function Message({ icon: Icon, tone = "plain", title, text, alone, children }: MessageProps) {
  const Title = alone ? "h1" : "h2";
  return (
    <div className={`message message-${tone}`} role={tone === "plain" ? "status" : "alert"}>
      <Icon className="icon" aria-hidden />
      <Title>{title}</Title>
      <p className="muted">{text}</p>
      {children && <div className="message-actions">{children}</div>}
    </div>
  );
}
