import { Folder, FolderPlus, FolderSearch, X } from "lucide-react";
import { useState } from "react";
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
};

export function FoldersCard() {
  const folders = useFolders();
  const add = useAddFolder();
  const remove = useRemoveFolder();
  const [notice, setNotice] = useState<Notice | null>(null);

  const onAdd = () => {
    if (add.isPending) return;
    setNotice(null);
    add.mutate(undefined, {
      onSuccess: (r) => r.added && setNotice({ kind: "done", text: `Added ${r.added}` }),
      onError: (e) => setNotice(toNotice(e)),
    });
  };

  const onRemove = (path: string) => {
    setNotice(null);
    remove.mutate(path, {
      onSuccess: () => setNotice({ kind: "done", text: `Overlook no longer looks in ${path}` }),
      onError: (e) => setNotice(toNotice(e)),
    });
  };

  const addButton = (
    <Button icon={FolderPlus} busy={add.isPending} aria-disabled={add.isPending} onClick={onAdd}>
      {add.isPending ? "Choosing…" : "Add folder"}
    </Button>
  );

  const list = folders.data ?? [];

  return (
    <Card className="folders-card">
      <div className="card-heading">
        <div className="tool-name">
          <h2>Folders</h2>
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
  );
}
