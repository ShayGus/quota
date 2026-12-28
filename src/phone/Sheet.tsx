/**
 * What a tap opens: a sheet at the bottom of the screen, which scrolls inside
 * itself when it is taller than the phone. The close button, Escape, the
 * phone's back gesture and a tap beside the sheet all close it.
 */
import { useId, useLayoutEffect, useRef, type JSX, type ReactNode } from "react";

export function Sheet({
  title,
  head,
  foot,
  children,
  onClose,
}: {
  readonly title: string;
  /** What stands beside the title. */
  readonly head?: ReactNode;
  readonly foot?: ReactNode;
  readonly children: ReactNode;
  readonly onClose: () => void;
}): JSX.Element {
  const ref = useRef<HTMLDialogElement | null>(null);
  const titleId = useId();
  // A layout effect, so the dialog closes while it is still on the page.
  useLayoutEffect(() => {
    // A closed dialog gives the focus back to the row that opened it.
    const dialog = ref.current;
    dialog?.showModal();
    return () => {
      dialog?.close();
    };
  }, []);
  return (
    <dialog
      ref={ref}
      className="sheet"
      aria-labelledby={titleId}
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
      onClick={(event) => {
        // Only the backdrop is the dialog itself; its content is within.
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div className="sheet-body">
        <header>
          <h2 id={titleId}>{title}</h2>
          {head}
        </header>
        {children}
        <footer>
          {foot}
          <button type="button" onClick={onClose}>
            Close
          </button>
        </footer>
      </div>
    </dialog>
  );
}
