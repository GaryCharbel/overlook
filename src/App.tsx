import * as RadixTooltip from "@radix-ui/react-tooltip";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { Shell, type Route } from "./app/Shell";
import { BranchesScreen } from "./features/branches/BranchesScreen";
import { GraphScreen } from "./features/graph/GraphScreen";
import { PullsScreen } from "./features/pulls/PullsScreen";
import { ReposScreen } from "./features/repos/ReposScreen";
import { SetupScreen } from "./features/setup/SetupScreen";

const BRANCHES_REPO_KEY = "overlook.branchesRepo";

export function makeQueryClient() {
  return new QueryClient({
    defaultOptions: { queries: { refetchOnWindowFocus: true } },
  });
}

export default function App({
  client,
  initialRoute = "repos",
}: {
  client?: QueryClient;
  /** The screen to start on (tests start elsewhere). */
  initialRoute?: Route;
}) {
  const [queryClient] = useState(() => client ?? makeQueryClient());
  const [route, setRoute] = useState<Route>(initialRoute);
  // The repository on the Branches screen, remembered between runs.
  const [branchesRepo, setBranchesRepo] = useState<string | null>(() => {
    try {
      return localStorage.getItem(BRANCHES_REPO_KEY);
    } catch {
      return null;
    }
  });
  const pickBranchesRepo = (path: string) => {
    setBranchesRepo(path);
    try {
      localStorage.setItem(BRANCHES_REPO_KEY, path);
    } catch {
      // Not remembered; still shown for this run.
    }
  };

  // A branch to find on the Graph screen ("Show in graph" on Branches).
  const [graphFocus, setGraphFocus] = useState<string | null>(null);

  // After switching screens (not on first load), move focus to the new
  // screen's title: the button that switched may no longer exist. Compared
  // with the previous route, so StrictMode's double effects don't trigger it.
  const prevRoute = useRef(route);
  useEffect(() => {
    if (prevRoute.current === route) return;
    prevRoute.current = route;
    document.querySelector<HTMLElement>("#main h1")?.focus();
  }, [route]);
  return (
    <QueryClientProvider client={queryClient}>
      <RadixTooltip.Provider delayDuration={300}>
        <Shell route={route} onNavigate={setRoute}>
          {route === "repos" ? (
            <ReposScreen
              onOpenSetup={() => setRoute("setup")}
              onOpenBranches={(path) => {
                pickBranchesRepo(path);
                setRoute("branches");
              }}
            />
          ) : route === "pulls" ? (
            <PullsScreen onOpenSetup={() => setRoute("setup")} />
          ) : route === "branches" ? (
            <BranchesScreen
              repoPath={branchesRepo}
              onPickRepo={pickBranchesRepo}
              onOpenSetup={() => setRoute("setup")}
              onShowInGraph={(branch) => {
                setGraphFocus(branch);
                setRoute("graph");
              }}
            />
          ) : route === "graph" ? (
            <GraphScreen
              repoPath={branchesRepo}
              onPickRepo={(path) => {
                setGraphFocus(null);
                pickBranchesRepo(path);
              }}
              onOpenSetup={() => setRoute("setup")}
              focusBranch={graphFocus}
            />
          ) : (
            <SetupScreen />
          )}
        </Shell>
      </RadixTooltip.Provider>
    </QueryClientProvider>
  );
}
