import { useQuery } from "@tanstack/react-query";
import { call } from "./core";

/** Mirrors `sources::tools::Check` in Rust. */
export type Check =
  | { state: "ok"; label: string }
  | { state: "unknown"; title: string; action: string }
  | { state: "warning"; title: string; action: string }
  | { state: "failed"; title: string; action: string };

export interface ToolsReport {
  git: Check;
  gh: Check;
  signIn: Check;
  /** The signed-in GitHub login, if gh knows it (also offline). */
  login: string | null;
  /** Unix seconds. */
  checkedAt: number;
}

export const toolsKey = ["tools-status"] as const;

export function useToolsStatus() {
  return useQuery({
    queryKey: toolsKey,
    queryFn: () => call<ToolsReport>("tools_status"),
    // Tools rarely change; re-check on demand (button, F5) or on focus.
    staleTime: 60_000,
    retry: false,
  });
}
