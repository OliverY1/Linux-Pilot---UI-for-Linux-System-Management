import { defineConfig } from "@playwright/test";
import base from "./playwright.config";

/**
 * Runs the browser workflow against a LinuxPilot that is already installed,
 * for example through `ssh -L 8080:127.0.0.1:8080 server`. It starts nothing
 * and creates no accounts: put two throwaway accounts (one in sudo) into
 * var/e2e/accounts.json first, as described in docs/testing.md.
 */
export default defineConfig({
  ...base,
  webServer: undefined,
  use: {
    ...base.use,
    baseURL: process.env.LINUXPILOT_E2E_BASE_URL ?? "http://127.0.0.1:8080",
  },
});
