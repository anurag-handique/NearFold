import { Star, X } from "lucide-react";
import { useSetting } from "../../app/context";
import { Button } from "../../shared/controls";
import { readList, writeList } from "../files/view";

const MOST = 50;

function useSavedQuestions() {
  const { value, supported, set } = useSetting("assistant.savedQuestions");
  const questions = readList<string>(value);
  return {
    supported,
    questions,
    has: (question: string) => questions.includes(question.trim()),
    /** Saves it, or takes it out again. */
    toggle: (question: string) => {
      const text = question.trim();
      const rest = questions.filter((each) => each !== text);
      set(writeList(rest.length < questions.length ? rest : [text, ...questions].slice(0, MOST)));
    },
  };
}

/** Questions the person keeps, to ask again with one click. */
export function SavedQuestions({ onAsk }: { onAsk(question: string): void }) {
  const { questions, toggle } = useSavedQuestions();
  if (questions.length === 0) return null;
  return (
    <section className="saved-questions" aria-labelledby="saved-questions">
      <h2 id="saved-questions" className="small muted">
        Saved questions
      </h2>
      <ul>
        {questions.map((question) => (
          <li key={question}>
            <button type="button" className="cut" title={question} onClick={() => onAsk(question)}>
              {question}
            </button>
            <Button look="icon" icon={X} aria-label={`Remove “${question}”`} onClick={() => toggle(question)} />
          </li>
        ))}
      </ul>
    </section>
  );
}

/** A star beside a question that was asked. */
export function SaveQuestion({ question }: { question: string }) {
  const { supported, has, toggle } = useSavedQuestions();
  // The text is stored in one line.
  const text = question.replaceAll(/\s+/g, " ").trim();
  if (!supported || !text) return null;
  const saved = has(text);
  return (
    <button type="button" aria-label="Save this question" aria-pressed={saved} title={saved ? "Saved. Click to remove it." : "Save this question, to ask it again"} onClick={() => toggle(text)}>
      <Star className="icon" aria-hidden />
    </button>
  );
}
