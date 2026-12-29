import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { call } from "./core";
import { reposKey } from "./repos";

/** Mirrors `commands::FolderEntry` in Rust. */
export interface FolderEntry {
  path: string;
  state: "ok" | "missing" | "notAFolder" | "unreachable";
}

interface FolderAdded {
  folders: FolderEntry[];
  /** null when the picker was cancelled. */
  added: string | null;
  /** Folders inside the added one, which it replaced. */
  replaced: string[];
}

export const foldersKey = ["folders"] as const;

export function useFolders() {
  return useQuery({
    queryKey: foldersKey,
    queryFn: () => call<FolderEntry[]>("folders_list"),
    retry: false,
  });
}

export function useAddFolder() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: () => call<FolderAdded>("folders_add"),
    onSuccess: (r) => {
      client.setQueryData(foldersKey, r.folders);
      // The folder list changed: the repositories found in it did too.
      if (r.added) void client.invalidateQueries({ queryKey: reposKey });
    },
  });
}

export function useRemoveFolder() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (path: string) => call<FolderEntry[]>("folders_remove", { path }),
    onSuccess: (folders) => {
      client.setQueryData(foldersKey, folders);
      void client.invalidateQueries({ queryKey: reposKey });
    },
  });
}
