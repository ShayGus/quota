/**
 * One reading on a card.
 *
 * On the computer a reading opens its details, so it is a button. The phone
 * page is read-only and has nothing to open: there the same reading is one
 * labelled image, read aloud whole and never offered as a control.
 */
import type { JSX, ReactNode } from "react";

/** A button, or the same content without one when there is nothing to press. */
export function Pressable({
  className,
  label,
  onPress,
  children,
}: {
  readonly className: string;
  /** What assistive technology reads instead of the content. */
  readonly label?: string | undefined;
  readonly onPress: (() => void) | undefined;
  readonly children: ReactNode;
}): JSX.Element {
  if (onPress === undefined) {
    return (
      <div
        className={className}
        role={label === undefined ? undefined : "img"}
        aria-label={label}
      >
        {children}
      </div>
    );
  }
  return (
    <button type="button" className={className} aria-label={label} onClick={onPress}>
      {children}
    </button>
  );
}
