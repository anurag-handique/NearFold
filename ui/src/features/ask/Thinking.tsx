import { useEffect, useState } from "react";

const WORD_MS = 2500;

/** That the model is at work: a small sign that breathes, and a word or two for what it does. */
export function Thinking({ words }: { words: readonly string[] }) {
  const [at, setAt] = useState(0);
  useEffect(() => {
    const timer = setInterval(() => setAt((now) => now + 1), WORD_MS);
    return () => clearInterval(timer);
  }, []);
  return (
    <p className="thinking muted">
      <span>{`${words[at % words.length]}…`}</span>
    </p>
  );
}
