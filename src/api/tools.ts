import { useQuery, useQueryClient } from "@tanstack/react-query";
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

const loginKey = ["github-login"] as const;

export function useToolsStatus() {
  const client = useQueryClient();
  return useQuery({
    queryKey: toolsKey,
    queryFn: async () => {
      const report = await call<ToolsReport>("tools_status");
      // Keep the remembered login in step with the latest check.
      client.setQueryData(loginKey, report.login);
      return report;
    },
    // Tools rarely change; re-check on demand (button, F5) or on focus.
    staleTime: 60_000,
    retry: false,
  });
}

/** The signed-in GitHub login, for picking out your own pull requests.
 * Read once (or taken from the last Setup check) and kept: it doesn't re-run
 * the tools check, which asks GitHub, on focus or F5. Updated whenever Setup
 * checks again. `null` when gh doesn't know an account. */
export function useGithubLogin(): string | null | undefined {
  const client = useQueryClient();
  return useQuery({
    queryKey: loginKey,
    queryFn: async () => (await call<ToolsReport>("tools_status")).login,
    initialData: () => client.getQueryData<ToolsReport>(toolsKey)?.login,
    staleTime: Infinity,
    gcTime: Infinity,
    refetchOnWindowFocus: false,
    retry: false,
    meta: { keepOnRefresh: true },
  }).data;
}
