import * as RadixTooltip from "@radix-ui/react-tooltip";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { Shell, type Route } from "./app/Shell";
import { PullsScreen } from "./features/pulls/PullsScreen";
import { ReposScreen } from "./features/repos/ReposScreen";
import { SetupScreen } from "./features/setup/SetupScreen";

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
            <ReposScreen onOpenSetup={() => setRoute("setup")} />
          ) : route === "pulls" ? (
            <PullsScreen onOpenSetup={() => setRoute("setup")} />
          ) : (
            <SetupScreen />
          )}
        </Shell>
      </RadixTooltip.Provider>
    </QueryClientProvider>
  );
}
