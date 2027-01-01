import { ChevronDown, CircleCheck, TriangleAlert, type LucideIcon } from "lucide-react";
import { useId, type ButtonHTMLAttributes, type ReactNode, type Ref } from "react";

type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & {
  look?: "normal" | "main" | "danger" | "link" | "icon";
  small?: boolean;
  icon?: LucideIcon | undefined;
  ref?: Ref<HTMLButtonElement>;
};

export function Button({ look = "normal", small, icon: Icon, children, className, ...rest }: ButtonProps) {
  const classes = ["button", `button-${look}`, small && "button-small", className].filter(Boolean);
  return (
    <button type="button" className={classes.join(" ")} {...rest}>
      {Icon && <Icon className="icon" aria-hidden />}
      {children}
    </button>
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

type LineProps = { icon?: LucideIcon; /** In place of an icon. */ mark?: ReactNode; title: ReactNode; detail?: ReactNode; children?: ReactNode };

/** One line in a panel: an icon, a title with a smaller line under it, then a status or control. */
export function Line({ icon: Icon, mark, title, detail, children }: LineProps) {
  return (
    <div className="line">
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
export function Progress({ label, paused, share }: ProgressProps) {
  const percent = share === undefined ? undefined : Math.floor(Math.min(share, 1) * 100);
  return (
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
