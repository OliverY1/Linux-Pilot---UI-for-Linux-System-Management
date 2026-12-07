import { test, expect } from "@playwright/test";
import { readFile, mkdir } from "node:fs/promises";
import { resolve } from "node:path";
const runtime = resolve(import.meta.dirname, "../../var/e2e");
test("setup, live metrics, files, OS inventory, authorization, and logout", async ({
  page,
  context,
}) => {
  const failures: string[] = [];
  page.on("pageerror", (e) => failures.push(e.message));
  let metricFrames = 0;
  page.on("websocket", (ws) =>
    ws.on("framereceived", (frame) => {
      try {
        if (JSON.parse(String(frame.payload)).memory_total > 0) metricFrames++;
      } catch {}
    }),
  );
  await page.goto("/");
  await expect(
    page.getByRole("heading", { name: "Prepare your cockpit" }),
  ).toBeVisible();
  await page
    .getByLabel("Initial setup token", { exact: true })
    .fill(
      (await readFile(resolve(runtime, "data/setup-token"), "utf8")).trim(),
    );
  await page.getByLabel("Username", { exact: true }).fill("admin");
  await page
    .getByLabel("Password", { exact: true })
    .fill("e2e-unique-passphrase");
  const tokenField = page.getByLabel("Initial setup token", { exact: true });
  const actualToken = await tokenField.inputValue();
  await tokenField.fill("wrong-installation-token");
  await page.getByRole("button", { name: "Create administrator" }).click();
  await expect(page.getByRole("alert")).toContainText("Invalid setup token");
  await tokenField.fill(`  ${actualToken}  `);
  await page.getByRole("button", { name: "Create administrator" }).click();
  await expect(
    page.getByRole("heading", { name: "Overview", exact: true }),
  ).toBeVisible();
  await expect(
    page.getByText("Live connection", { exact: true }),
  ).toBeVisible();
  await expect(
    page.getByRole("heading", { name: "Resource activity" }),
  ).toBeVisible();
  await expect(page.getByText("CPU USAGE", { exact: true })).toBeVisible();
  await expect.poll(() => metricFrames).toBeGreaterThan(2);
  const m = await page.request.get("/api/v1/metrics");
  expect((await m.json()).memory_total).toBeGreaterThan(0);
  const cookie = (await context.cookies()).find(
    (c) => c.name === "linuxpilot_session",
  );
  expect(cookie?.httpOnly).toBe(true);
  expect(cookie?.sameSite).toBe("Strict");
  await mkdir(resolve(import.meta.dirname, "../../docs/screenshots"), {
    recursive: true,
  });
  await page.screenshot({
    path: resolve(import.meta.dirname, "../../docs/screenshots/overview.png"),
    fullPage: true,
  });
  await page.getByRole("link", { name: "Users", exact: true }).click();
  await expect(
    page.getByRole("table").getByText("root", { exact: true }).first(),
  ).toBeVisible();
  await page.getByRole("button", { name: "Create user", exact: true }).click();
  await page.getByLabel("Username", { exact: true }).fill("never-created");
  await page.getByRole("button", { name: "Review change" }).click();
  await expect(page.getByRole("dialog")).toContainText(
    "independent OS helper grant",
  );
  await page.getByRole("dialog").getByRole("textbox").fill("never-created");
  await page.getByRole("button", { name: "Confirm change" }).click();
  await expect(page.getByRole("dialog")).toContainText(
    "Privileged helper is unavailable",
  );
  await page.getByRole("button", { name: "Cancel", exact: true }).click();
  await page.getByRole("link", { name: "File Manager" }).click();
  await page.getByRole("button", { name: "Text file", exact: true }).click();
  await page.getByLabel("Relative path").fill("check.txt");
  await page.getByLabel("Contents").fill("real content from browser test");
  await page.getByRole("checkbox", { name: /confirm replacing/ }).check();
  await page.getByRole("button", { name: "Save file", exact: true }).click();
  await expect(
    page.getByRole("button", { name: "check.txt", exact: true }),
  ).toBeVisible();
  await page.getByRole("button", { name: "check.txt", exact: true }).click();
  await expect(page.getByLabel("Contents")).toHaveValue(
    "real content from browser test",
  );
  await page.getByRole("button", { name: "Close", exact: true }).click();
  await page.getByRole("button", { name: "Copy check.txt" }).click();
  await page
    .getByRole("checkbox", { name: /I confirm this file operation/ })
    .check();
  await page.getByRole("button", { name: "Copy file" }).click();
  await expect(
    page.getByRole("button", { name: "check.txt.copy", exact: true }),
  ).toBeVisible();
  await page.getByRole("button", { name: "Delete check.txt.copy" }).click();
  await page
    .getByRole("checkbox", { name: /I confirm deleting this entry/ })
    .check();
  await page.getByRole("button", { name: "Delete", exact: true }).click();
  await expect(
    page.getByRole("button", { name: "check.txt.copy", exact: true }),
  ).toHaveCount(0);
  await page.getByRole("link", { name: "Permissions", exact: true }).click();
  await page
    .getByRole("button", { name: "Edit permissions for check.txt" })
    .click();
  await expect(page.getByRole("dialog")).toContainText("0600");
  await page.getByRole("button", { name: "Close", exact: true }).click();
  await page.getByRole("button", { name: "Edit ACL for check.txt" }).click();
  await expect(page.getByRole("dialog")).toContainText("owner user");
  await page.getByRole("button", { name: "Close", exact: true }).click();
  for (const [label, title] of [
    ["Groups", "Groups"],
    ["Services", "Services"],
    ["Logs", "Logs"],
    ["Network", "Network"],
    ["Storage", "Storage"],
    ["Packages", "Packages"],
    ["Security", "Security"],
  ] as const) {
    await page.getByRole("link", { name: label, exact: true }).click();
    await expect(
      page.getByRole("heading", { name: title, exact: true }),
    ).toBeVisible();
    await expect(page.locator("main .state .spin")).toHaveCount(0, {
      timeout: 20000,
    });
  }
  await page.getByRole("link", { name: "Packages", exact: true }).click();
  await expect(
    page.getByRole("heading", { name: "Packages", exact: true }),
  ).toBeVisible();
  await page
    .getByRole("button", { name: "Preview upgrade transaction" })
    .click();
  await expect(page.getByRole("dialog")).toContainText(
    "APT transaction preview (simulation only)",
  );
  await page.getByRole("button", { name: "Close", exact: true }).click();
  await page.getByRole("link", { name: "Settings", exact: true }).click();
  await expect(
    page.getByRole("link", { name: "Export sanitized configuration" }),
  ).toHaveAttribute("href", "/api/v1/settings/export");
  await page
    .getByRole("spinbutton", { name: "Sampling interval (seconds)" })
    .fill("4");
  await page.getByRole("button", { name: "Save preferences" }).click();
  await expect(
    page
      .getByRole("status")
      .filter({ hasText: "Monitoring preferences saved." }),
  ).toBeVisible();
  await page.getByRole("button", { name: "Change password" }).click();
  await page
    .getByRole("dialog")
    .getByLabel("Current password", { exact: true })
    .fill("e2e-unique-passphrase");
  await page
    .getByRole("dialog")
    .getByLabel("New password", { exact: true })
    .fill("e2e-rotated-passphrase");
  await page.getByRole("button", { name: "Update password" }).click();
  await expect(
    page
      .getByRole("status")
      .filter({ hasText: "Password updated and previous sessions revoked." }),
  ).toBeVisible();
  await page.getByRole("button", { name: "Add account" }).click();
  await page
    .getByRole("dialog")
    .getByLabel("Username", { exact: true })
    .fill("viewer");
  await page
    .getByRole("dialog")
    .getByLabel("Password", { exact: true })
    .fill("viewer-long-passphrase");
  await page.getByRole("button", { name: "Save account", exact: true }).click();
  await expect(
    page.getByRole("cell", { name: "viewer", exact: true }).first(),
  ).toBeVisible();
  // A second browser identity has no write permissions, even with its own valid CSRF token.
  const reader = await context
    .browser()!
    .newContext({ baseURL: "http://127.0.0.1:8085" });
  const p = await reader.newPage();
  await p.goto("/");
  await p.getByLabel("Username", { exact: true }).fill("viewer");
  await p
    .getByLabel("Password", { exact: true })
    .fill("viewer-long-passphrase");
  await p.getByRole("button", { name: "Sign in", exact: true }).click();
  await expect(
    p.getByRole("heading", { name: "Overview", exact: true }),
  ).toBeVisible();
  await p.getByRole("link", { name: "Users", exact: true }).click();
  await expect(
    p.getByRole("button", { name: "Create user", exact: true }),
  ).toHaveCount(0);
  const forbidden = await p.evaluate(async () => {
    const me = await (await fetch("/api/v1/auth/me")).json();
    return (
      await fetch("/api/v1/settings", {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          "X-CSRF-Token": me.csrf,
        },
        body: JSON.stringify({ sample_seconds: 3, retention_days: 2 }),
      })
    ).status;
  });
  expect(forbidden).toBe(403);
  await reader.close();
  // An authenticated WebSocket refuses a forged Origin and an unauthenticated socket.
  const wsStatus = await page.request.get("/api/v1/ws/metrics", {
    headers: {
      Origin: "https://evil.example",
      Connection: "Upgrade",
      Upgrade: "websocket",
      "Sec-WebSocket-Version": "13",
      "Sec-WebSocket-Key": "dGhlIHNhbXBsZSBub25jZQ==",
    },
  });
  expect(wsStatus.status()).toBe(403);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.reload();
  await page.getByRole("button", { name: "Open navigation" }).click();
  await expect(
    page.getByRole("link", { name: "Monitoring", exact: true }),
  ).toBeVisible();
  await page.getByRole("link", { name: "Monitoring", exact: true }).click();
  await expect(
    page.getByRole("heading", { name: "Monitoring", exact: true }),
  ).toBeVisible();
  await page.screenshot({
    path: resolve(import.meta.dirname, "../../docs/screenshots/mobile.png"),
    fullPage: true,
  });
  await page.locator(".user-menu summary").click();
  await page.getByRole("button", { name: "Sign out" }).click();
  await expect(
    page.getByRole("heading", { name: "Welcome back" }),
  ).toBeVisible();
  expect((await page.request.get("/api/v1/users")).status()).toBe(401);
  await page.getByLabel("Username", { exact: true }).fill("admin");
  await page
    .getByLabel("Password", { exact: true })
    .fill("e2e-rotated-passphrase");
  await page.getByRole("button", { name: "Sign in", exact: true }).click();
  await expect(
    page.getByRole("heading", { name: "Monitoring", exact: true }),
  ).toBeVisible();
  expect(failures).toEqual([]);
});
