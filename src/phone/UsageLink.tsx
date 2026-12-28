/** The link from a read-only page to the provider's own usage page. */
import type { JSX } from "react";

import { Icon } from "../shared/ui/Icon";

/** Opens `href` in the browser, telling the provider nothing about this page. */
export function UsageLink({
  href,
  subject,
}: {
  readonly href: string;
  /** Whose usage it is, so each link has a name of its own. */
  readonly subject: string;
}): JSX.Element {
  return (
    <a
      href={href}
      target="_blank"
      rel="noopener noreferrer"
      aria-label={`Usage page for ${subject}`}
    >
      Usage page
      <Icon name="external" />
    </a>
  );
}
