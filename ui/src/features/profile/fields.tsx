import { useState } from "react";

export const LONGEST_NAME = 60;

const two = (number: number) => String(number).padStart(2, "0");

function today(): string {
  const now = new Date();
  return `${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())}`;
}

type BirthDateProps = { /** For the label beside it. */ id?: string; /** When there is none. */ label?: string; value: string | null; onChange(date: string | null): void; onBlur?: () => void };

/** The system's own date field, in the order of day, month and year that the person is used to. */
export function BirthDate({ id, label, value, onChange, onBlur }: BirthDateProps) {
  const [latest] = useState(today);
  return (
    <input
      id={id}
      type="date"
      aria-label={label}
      min="1900-01-01"
      max={latest}
      value={value ?? ""}
      onChange={(event) => onChange(event.target.value || null)}
      onBlur={onBlur}
    />
  );
}
