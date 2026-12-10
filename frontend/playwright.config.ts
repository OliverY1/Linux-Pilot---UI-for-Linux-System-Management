import { defineConfig } from "@playwright/test";
export default defineConfig({
  testDir: "./e2e",
  fullyParallel: false,
  workers: 1,
  retries: 0,
  timeout: 45000,
  expect: { timeout: 10000 },
  use: {
    baseURL: "http://127.0.0.1:8085",
    headless: true,
    reducedMotion: "reduce",
    trace: "retain-on-failure",
  },
  webServer: {
    command: "node ../scripts/e2e-server.mjs",
    url: "http://127.0.0.1:8085/api/v1/auth/status",
    reuseExistingServer: false,
    timeout: 60000,
    // Lets e2e-server.mjs remove the disposable Linux accounts it created.
    gracefulShutdown: { signal: "SIGTERM", timeout: 15000 },
  },
  reporter: "list",
});
