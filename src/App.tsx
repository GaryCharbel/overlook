import * as RadixTooltip from "@radix-ui/react-tooltip";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { useState } from "react";
import { Shell, type Route } from "./app/Shell";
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
  return (
    <QueryClientProvider client={queryClient}>
      <RadixTooltip.Provider delayDuration={300}>
        <Shell route={route} onNavigate={setRoute}>
          {route === "repos" ? (
            <ReposScreen onOpenSetup={() => setRoute("setup")} />
          ) : (
            <SetupScreen />
          )}
        </Shell>
      </RadixTooltip.Provider>
    </QueryClientProvider>
  );
}
