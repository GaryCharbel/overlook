import type { ReactNode } from "react";
import { Tooltip } from "./components";

/** "1 change", "3 changes". */
export function plural(n: number, one: string, many = `${one}s`) {
  return `${n} ${n === 1 ? one : many}`;
}

/** "Title. Action" without a doubled full stop. */
export function sentence(title: string, action: string) {
  return `${title.replace(/[.\s]+$/, "")}. ${action}`;
}

/** A tag or chip with a hover tooltip and the same words for screen readers.
 * Not focusable: a page of cards shouldn't add dozens of tab stops. Anything
 * a user must act on is also shown as text on the card. */
export function Hint({ tip, children }: { tip: string; children: ReactNode }) {
  return (
    <Tooltip content={tip}>
      <span className="chip-trigger">
        {children}
        <span className="visually-hidden">: {tip}</span>
      </span>
    </Tooltip>
  );
}
