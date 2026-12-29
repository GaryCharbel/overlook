import { defineConfig } from "@playwright/test";

// Renders the built frontend with a mocked Tauri bridge and sample data.
// Uses the installed Microsoft Edge (same engine as WebView2): no download.
export default defineConfig({
  testDir: "e2e",
  workers: 1,
  reporter: "list",
  use: {
    channel: "msedge",
    baseURL: "http://localhost:4173",
    viewport: { width: 1100, height: 700 },
  },
  webServer: {
    command: "npx vite preview --port 4173 --strictPort",
    url: "http://localhost:4173",
    reuseExistingServer: true,
  },
});
