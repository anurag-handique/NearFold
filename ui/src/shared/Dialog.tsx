import { useEffect, useId, useRef, type ReactNode } from "react";

type DialogProps = { title: string; onClose(): void; wide?: boolean; bare?: boolean; children: ReactNode };

/**
 * The browser's own modal dialog: it keeps focus inside, closes with Escape and gives focus back. A bare one also closes with a
 * press outside it. The others do not, because a slip would throw away what was typed, or a recovery key not yet written down.
 */
export function Dialog({ title, onClose, wide, bare, children }: DialogProps) {
  const ref = useRef<HTMLDialogElement>(null);
  const id = useId();
  useEffect(() => {
    const dialog = ref.current;
    const before = document.activeElement;
    if (dialog && !dialog.open) dialog.showModal();
    return () => {
      dialog?.close();
      if (before instanceof HTMLElement && before.isConnected) before.focus();
    };
  }, []);
  const className = ["dialog", wide && "dialog-wide", bare && "dialog-bare"].filter(Boolean).join(" ");
  return (
    <dialog
      ref={ref}
      className={className}
      aria-labelledby={bare ? undefined : id}
      aria-label={bare ? title : undefined}
      // Around the dialog there is only its backdrop, and a press on that arrives here with the dialog itself as the target.
      onPointerDown={(event) => bare && event.target === event.currentTarget && onClose()}
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
    >
      {!bare && <h2 id={id}>{title}</h2>}
      {children}
    </dialog>
  );
}
