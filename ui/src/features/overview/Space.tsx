import { ChevronDown, Folder } from "lucide-react";
import { useId } from "react";
import { useApp, useAppState } from "../../app/context";
import type { Core } from "../../bridge/core";
import { Button } from "../../shared/controls";
import { formatCount, formatSize } from "../../shared/format";
import { MenuButton } from "../../shared/Menu";
import { typeColors } from "../../shared/type-colors";
import { byType } from "../storage/uses";
import { useAnswer } from "../use-answer";

const TYPES_SHOWN = 6;
const askStorage = (core: Core) => core.getStorageSummary();

/** Whole percentages that add up to 100: what rounding down leaves goes to the largest fractions. Something is never written as 0%. */
export function percents(amounts: readonly number[]): string[] {
  const whole = amounts.reduce((all, each) => all + each, 0);
  if (whole === 0) return amounts.map(() => "0%");
  const exact = amounts.map((each) => (each / whole) * 100);
  const left = 100 - exact.reduce((all, each) => all + Math.floor(each), 0);
  const raised = new Set(
    exact
      .map((each, index) => ({ index, fraction: each % 1 }))
      .toSorted((a, b) => b.fraction - a.fraction)
      .slice(0, Math.round(left))
      .map(({ index }) => index),
  );
  return exact.map((each, index) => {
    const percent = Math.floor(each) + (raised.has(index) ? 1 : 0);
    return percent === 0 && each > 0 ? "<1%" : `${percent}%`;
  });
}

/** How much space the folders use, and what uses it: one number, one bar, and a list that names each part. */
export function Space() {
  const { openSettings, openStorage, showDialog } = useApp();
  const { roots } = useAppState();
  const { answer, problem, retry } = useAnswer(askStorage);
  const id = useId();
  const uses = answer ? byType(answer) : [];
  // "Other" joins what is left over, so that there are never two of such groups.
  const shown = uses.length > TYPES_SHOWN ? uses.filter(({ key }) => key !== "other").slice(0, TYPES_SHOWN - 1) : uses;
  const rest = uses.filter((use) => !shown.includes(use));
  const parts = rest.length
    ? [
        ...shown,
        {
          key: "rest",
          label: "Everything else",
          bytes: rest.reduce((all, { bytes }) => all + bytes, 0),
          files: rest.reduce((all, { files }) => all + files, 0),
        },
      ]
    : shown;
  const shares = percents(parts.map(({ bytes }) => bytes));
  const colors = typeColors(parts.map(({ key }) => key));
  return (
    <section aria-labelledby={id}>
      <h2 id={id} className="hidden">
        What uses space
      </h2>
      <div className="space-total">
        <strong>{answer ? formatSize(answer.bytes) : "–"}</strong>
        {answer ? (
          <span className="muted">
            {`in ${formatCount(answer.files, "file")} across `}
            <Button look="link" onClick={() => openSettings("folders")}>
              {formatCount(roots.length, "folder")}
            </Button>
          </span>
        ) : (
          <span className="muted">{problem ?? "Adding up…"}</span>
        )}
        <span className="space-links">
          {problem && !answer ? (
            <Button small aria-label="Try again: What uses space" onClick={retry}>
              Try again
            </Button>
          ) : (
            <Button look="link" onClick={() => openStorage("types")}>
              Open Storage
            </Button>
          )}
          {/* It asks before it removes one. */}
          <MenuButton
            link
            label="Remove folder"
            text="Remove folder"
            icon={ChevronDown}
            groups={[roots.map(({ id: rootId, displayPath }) => ({ label: displayPath, icon: Folder, onSelect: () => showDialog({ name: "remove", rootId }) }))]}
          />
        </span>
      </div>
      <div className="space-bar" aria-hidden>
        {parts.map(
          ({ key, label, bytes }, index) =>
            bytes > 0 && <i key={key} title={`${label}: ${shares[index]}, ${formatSize(bytes)}`} style={{ flexGrow: bytes, background: colors.get(key) }} />,
        )}
      </div>
      {parts.length > 0 && (
        <ul className="space-parts">
          {parts.map(({ key, label, bytes, files }, index) => (
            <li key={key}>
              <span className="small muted">
                <i style={{ background: colors.get(key) }} aria-hidden />
                {label}
              </span>
              <strong>{shares[index]}</strong>
              <span className="small muted">{`${formatSize(bytes)}, ${formatCount(files, "file")}`}</span>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
