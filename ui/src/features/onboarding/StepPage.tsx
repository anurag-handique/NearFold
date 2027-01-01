import { useEffect, useRef, type ReactNode } from "react";
import { Mark } from "../../shared/Mark";

type StepProps = { title: string; intro: string; mark?: "large" | "small"; children: ReactNode };

/** One of the first steps, alone in the window. */
export function StepPage({ title, intro, mark, children }: StepProps) {
  const heading = useRef<HTMLHeadingElement>(null);
  // A new step is a new page, so a screen reader starts at its title. A step with a field starts in that.
  useEffect(() => {
    if (!(document.activeElement instanceof HTMLInputElement)) heading.current?.focus();
  }, []);
  return (
    <main className={mark === "large" ? "step step-welcome" : "step"}>
      <div className="step-content">
        {mark && <Mark />}
        <h1 ref={heading} tabIndex={-1}>
          {title}
        </h1>
        <p className="step-intro muted">{intro}</p>
        {children}
      </div>
    </main>
  );
}
