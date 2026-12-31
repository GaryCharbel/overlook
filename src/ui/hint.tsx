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
 * Not focusable by default: a page of cards shouldn't add dozens of tab
 * stops. Anything a user must act on is also shown as text on the card.
 *
 * `focusable`: for a tip whose words aren't on the page anywhere else (the
 * names of folded worktrees), so keyboard users can read it too. The tooltip
 * opens on focus and is announced as the tag's description, so the words
 * for reading mode sit next to the tag, not inside it: either way they're
 * read once. */
export function Hint({
  tip,
  children,
  focusable = false,
}: {
  tip: string;
  children: ReactNode;
  focusable?: boolean;
}) {
  if (focusable) {
    return (
      <>
        <Tooltip content={tip}>
          <span className="chip-trigger" tabIndex={0}>
            {children}
          </span>
        </Tooltip>
        <span className="visually-hidden">: {tip}</span>
      </>
    );
  }
  return (
    <Tooltip content={tip}>
      <span className="chip-trigger">
        {children}
        <span className="visually-hidden">: {tip}</span>
      </span>
    </Tooltip>
  );
}
