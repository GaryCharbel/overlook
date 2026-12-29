import * as RadixTooltip from "@radix-ui/react-tooltip";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { useState } from "react";
import { Shell, type Route } from "./app/Shell";
import { SetupScreen } from "./features/setup/SetupScreen";

export function makeQueryClient() {
  return new QueryClient({
    defaultOptions: { queries: { refetchOnWindowFocus: true } },
  });
}

const SCREENS: Record<Route, () => React.JSX.Element> = {
  setup: SetupScreen,
};

export default function App({ client }: { client?: QueryClient }) {
  const [queryClient] = useState(() => client ?? makeQueryClient());
  const [route, setRoute] = useState<Route>("setup");
  const Screen = SCREENS[route];
  return (
    <QueryClientProvider client={queryClient}>
      <RadixTooltip.Provider delayDuration={300}>
        <Shell route={route} onNavigate={setRoute}>
          <Screen />
        </Shell>
      </RadixTooltip.Provider>
    </QueryClientProvider>
  );
}
