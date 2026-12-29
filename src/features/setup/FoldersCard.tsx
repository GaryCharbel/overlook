import { Folder, FolderPlus, FolderSearch, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { CoreError } from "../../api/core";
import { useAddFolder, useFolders, useRemoveFolder, type FolderEntry } from "../../api/folders";
import {
  Button,
  Card,
  EmptyState,
  ErrorState,
  InfoTip,
  LoadingRows,
  RichText,
  StatusChip,
  Tooltip,
} from "../../ui/components";

type Notice = { kind: "done"; text: string } | { kind: "error"; title: string; action: string };

function toNotice(e: unknown): Notice {
  return e instanceof CoreError
    ? { kind: "error", title: e.message, action: e.action }
    : {
        kind: "error",
        title: String(e),
        action: "Try again. If it keeps happening, restart Overlook.",
      };
}

const STATE_HELP: Record<Exclude<FolderEntry["state"], "ok">, { label: string; action: string }> = {
  missing: {
    label: "Missing",
    action: "This folder doesn't exist any more. Reconnect the drive, or remove it from the list.",
  },
  notAFolder: {
    label: "Not a folder",
    action: "This path is now a file, not a folder. Remove it and add the right folder.",
  },
  unreachable: {
    label: "Can't reach",
    action:
      "Overlook can't reach this folder right now. Check the drive, the network connection or the folder's permissions, then press F5.",
  },
};

/** Which control should get focus after the list changes. */
type FocusTarget = { kind: "add" } | { kind: "remove"; path: string };

export function FoldersCard() {
  const folders = useFolders();
  const add = useAddFolder();
  const remove = useRemoveFolder();
  const [notice, setNotice] = useState<Notice | null>(null);
  const cardRef = useRef<HTMLDivElement>(null);
  const [focusTarget, setFocusTarget] = useState<FocusTarget | null>(null);

  // After an add or remove the focused button may be gone (its row was
  // removed, or the Add button moved between the empty state and the
  // heading): move focus to the next sensible control.
  useEffect(() => {
    if (!focusTarget || !cardRef.current) return;
    const selector =
      focusTarget.kind === "remove"
        ? `[data-remove="${CSS.escape(focusTarget.path)}"]`
        : "[data-add-folder]";
    // One attempt only: if the target isn't there (the list failed to load,
    // say), fall back to the card title rather than jumping later.
    const el =
      cardRef.current.querySelector<HTMLElement>(selector) ??
      cardRef.current.querySelector<HTMLElement>("h2");
    el?.focus();
    setFocusTarget(null);
  }, [focusTarget]);

  const onAdd = () => {
    if (add.isPending) return;
    setNotice(null);
    add.mutate(undefined, {
      onSuccess: (r) => {
        setFocusTarget({ kind: "add" });
        if (!r.added) return;
        const n = r.replaced.length;
        const replaced =
          n === 0 ? "" : ` It replaces ${n === 1 ? "1 folder" : `${n} folders`} inside it.`;
        setNotice({ kind: "done", text: `Added ${r.added}.${replaced}` });
      },
      onError: (e) => {
        setNotice(toNotice(e));
        setFocusTarget({ kind: "add" });
      },
    });
  };

  const onRemove = (path: string) => {
    setNotice(null);
    const current = folders.data ?? [];
    const i = current.findIndex((f) => f.path === path);
    const next = current[i + 1] ?? current[i - 1];
    remove.mutate(path, {
      onSuccess: () => {
        setNotice({ kind: "done", text: `Overlook no longer looks in ${path}` });
        setFocusTarget(next ? { kind: "remove", path: next.path } : { kind: "add" });
      },
      onError: (e) => setNotice(toNotice(e)),
    });
  };

  const addButton = (
    <Button
      icon={FolderPlus}
      busy={add.isPending}
      aria-disabled={add.isPending}
      onClick={onAdd}
      data-add-folder=""
    >
      {add.isPending ? "Choosing…" : "Add folder"}
    </Button>
  );

  const list = folders.data ?? [];

  return (
    <div ref={cardRef}>
      <Card className="folders-card">
        <div className="card-heading">
          <div className="tool-name">
            <h2 tabIndex={-1}>Folders</h2>
            <InfoTip label="Folders">
              Overlook finds repositories inside these folders. Removing one only changes Overlook's
              list; nothing on disk is touched.
            </InfoTip>
          </div>
          {list.length > 0 && addButton}
        </div>

        <p className="visually-hidden" role="status" aria-live="polite">
          {notice?.kind === "done" ? notice.text : ""}
        </p>
        {notice?.kind === "done" && <p className="notice notice-done">{notice.text}</p>}
        {notice?.kind === "error" && (
          <div className="notice notice-error" role="alert">
            <p className="tool-problem">{notice.title}</p>
            <p className="tool-action">
              <RichText text={notice.action} />
            </p>
          </div>
        )}

        {folders.isPending ? (
          <LoadingRows rows={2} label="Loading your folders" />
        ) : folders.error ? (
          <ErrorState
            title={folders.error.message}
            action={
              folders.error instanceof CoreError
                ? folders.error.action
                : "Try again. If it keeps failing, restart Overlook."
            }
            onRetry={() => void folders.refetch()}
          />
        ) : list.length === 0 ? (
          <EmptyState icon={FolderSearch} title="No folders yet" action={addButton} />
        ) : (
          <ul className="folder-list">
            {list.map((f) => {
              const problem = f.state === "ok" ? null : STATE_HELP[f.state];
              return (
                <li key={f.path} className="folder-row">
                  <Folder aria-hidden size="1.25rem" className="folder-icon" />
                  <div className="tool-main">
                    <p className="folder-path">{f.path}</p>
                    {problem && <p className="tool-action">{problem.action}</p>}
                  </div>
                  {problem && <StatusChip status="warning" label={problem.label} />}
                  <Tooltip content="Stop looking in this folder">
                    <button
                      type="button"
                      className="icon-button"
                      aria-label={`Remove ${f.path}`}
                      data-remove={f.path}
                      aria-disabled={remove.isPending}
                      onClick={() => !remove.isPending && onRemove(f.path)}
                    >
                      <X aria-hidden size="1.1rem" />
                    </button>
                  </Tooltip>
                </li>
              );
            })}
          </ul>
        )}
      </Card>
    </div>
  );
}
