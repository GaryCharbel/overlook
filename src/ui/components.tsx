import * as RadixTooltip from "@radix-ui/react-tooltip";
import {
  AlertTriangle,
  CheckCircle2,
  CircleHelp,
  Info,
  Loader2,
  XCircle,
  type LucideIcon,
} from "lucide-react";
import type { ButtonHTMLAttributes, ReactNode } from "react";

/* ---------------------------------------------------------------- tooltip */

export function Tooltip({
  content,
  children,
  open,
}: {
  content: ReactNode;
  children: ReactNode;
  /** Shown or hidden by the caller (e.g. while a row has keyboard focus);
   * left out, it follows hover and focus as usual. */
  open?: boolean;
}) {
  return (
    <RadixTooltip.Root open={open}>
      <RadixTooltip.Trigger asChild>{children}</RadixTooltip.Trigger>
      <RadixTooltip.Portal>
        <RadixTooltip.Content className="tooltip" sideOffset={6} collisionPadding={8}>
          {content}
          <RadixTooltip.Arrow className="tooltip-arrow" />
        </RadixTooltip.Content>
      </RadixTooltip.Portal>
    </RadixTooltip.Root>
  );
}

/** The (i) next to a title. Explanations live here, never under titles. */
export function InfoTip({ label, children }: { label: string; children: ReactNode }) {
  return (
    <Tooltip content={children}>
      <button type="button" className="info-tip" aria-label={`About ${label}`}>
        <Info aria-hidden size="1em" />
      </button>
    </Tooltip>
  );
}

/* ----------------------------------------------------------------- status */

export type Status = "ok" | "running" | "warning" | "failed" | "unknown";

const STATUS_ICON: Record<Status, LucideIcon> = {
  ok: CheckCircle2,
  running: Loader2,
  warning: AlertTriangle,
  failed: XCircle,
  unknown: CircleHelp,
};

export const STATUS_WORD: Record<Status, string> = {
  ok: "Working",
  running: "Running",
  warning: "Needs attention",
  failed: "Not working",
  unknown: "Unknown",
};

/** Status is never colour alone: icon + word + colour. */
export function StatusChip({ status, label }: { status: Status; label?: string }) {
  const Icon = STATUS_ICON[status];
  return (
    <span className={`status-chip status-${status}`}>
      <Icon aria-hidden size="1em" className={status === "running" ? "spin" : undefined} />
      {label ?? STATUS_WORD[status]}
    </span>
  );
}

/** Inline status for dense rows: icon + word in the status colour. `quiet`
 * is for facts that need no attention (in sync, no pull requests). */
export function Mark({
  status,
  label,
  quiet,
}: {
  status?: Status;
  label: string;
  quiet?: boolean;
}) {
  const Icon = status ? STATUS_ICON[status] : null;
  return (
    <span className={`mark ${quiet || !status ? "mark-quiet" : `mark-${status}`}`}>
      {Icon && (
        <Icon aria-hidden size="1em" className={status === "running" ? "spin" : undefined} />
      )}
      {label}
    </span>
  );
}

export function StatusIcon({ status }: { status: Status }) {
  const Icon = STATUS_ICON[status];
  return (
    <span className={`status-icon status-${status}`} aria-hidden>
      <Icon size="1.25em" />
    </span>
  );
}

/* ----------------------------------------------------------------- layout */

export function Card({ children, className = "" }: { children: ReactNode; className?: string }) {
  return <section className={`card ${className}`}>{children}</section>;
}

export function PageHeader({
  title,
  info,
  meta,
  actions,
}: {
  title: string;
  info?: ReactNode;
  /** What's on screen and how fresh it is, on the same row as the title. */
  meta?: ReactNode;
  actions?: ReactNode;
}) {
  return (
    <header className="page-header">
      <div className="page-title">
        <h1 tabIndex={-1}>{title}</h1>
        {info && <InfoTip label={title}>{info}</InfoTip>}
      </div>
      <div className="page-meta">{meta}</div>
      {actions && <div className="page-actions">{actions}</div>}
    </header>
  );
}

export function Button({
  variant = "primary",
  icon: Icon,
  busy,
  children,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: "primary" | "secondary";
  icon?: LucideIcon;
  busy?: boolean;
}) {
  return (
    <button type="button" className={`button button-${variant}`} {...rest}>
      {Icon && <Icon aria-hidden size="1.1em" className={busy ? "spin" : undefined} />}
      {children}
    </button>
  );
}

/* ----------------------------------------------------------------- states */

export function LoadingRows({ rows, label }: { rows: number; label: string }) {
  return (
    <div className="loading-rows" aria-label={label}>
      {Array.from({ length: rows }, (_, i) => (
        <div key={i} className="skeleton-row" aria-hidden>
          <span className="skeleton skeleton-icon" />
          <span className="skeleton skeleton-line" />
          <span className="skeleton skeleton-chip" />
        </div>
      ))}
    </div>
  );
}

export function EmptyState({
  icon: Icon,
  title,
  action,
}: {
  icon: LucideIcon;
  title: string;
  action?: ReactNode;
}) {
  return (
    <div className="state state-empty">
      <Icon aria-hidden size="2.5rem" className="state-icon" />
      <h2>{title}</h2>
      {action}
    </div>
  );
}

/** Errors say what happened and what to do, with a way to retry. */
export function ErrorState({
  title,
  action,
  onRetry,
  retryLabel = "Try again",
}: {
  title: string;
  action: string;
  onRetry?: () => void;
  retryLabel?: string;
}) {
  return (
    <div className="state state-error" role="alert">
      <XCircle aria-hidden size="2.5rem" className="state-icon" />
      <h2>{title}</h2>
      <p className="state-action">
        <RichText text={action} />
      </p>
      {onRetry && (
        <Button variant="secondary" onClick={onRetry}>
          {retryLabel}
        </Button>
      )}
    </div>
  );
}

/** Renders `code` spans written with backticks in messages from the core. */
export function RichText({ text }: { text: string }) {
  const parts = text.split(/(`[^`]+`)/g);
  return (
    <>
      {parts.map((p, i) =>
        p.startsWith("`") && p.endsWith("`") && p.length > 1 ? (
          <code key={i}>{p.slice(1, -1)}</code>
        ) : (
          <span key={i}>{p}</span>
        ),
      )}
    </>
  );
}
