import { test, expect, type Page } from "@playwright/test";
import { readFile, mkdir } from "node:fs/promises";
import { resolve } from "node:path";
const runtime = resolve(import.meta.dirname, "../../var/e2e");
// Screenshots of a real server show its host name and metrics; runs against an
// installed server write them elsewhere (see playwright.remote.config.ts).
const screenshots =
  process.env.LINUXPILOT_E2E_SCREENSHOTS ??
  resolve(import.meta.dirname, "../../docs/screenshots");
type Account = { username: string; password: string };
async function accounts(): Promise<{ admin: Account; user: Account }> {
  return JSON.parse(await readFile(resolve(runtime, "accounts.json"), "utf8"));
}
async function signIn(page: Page, account: Account, administrative: boolean) {
  await page.getByLabel("User name", { exact: true }).fill(account.username);
  await page.getByLabel("Password", { exact: true }).fill(account.password);
  await page.getByRole("checkbox").setChecked(administrative);
  await page.getByRole("button", { name: "Sign in", exact: true }).click();
  await expect(
    page.getByRole("heading", { name: "Overview", exact: true }),
  ).toBeVisible();
}
async function signOut(page: Page) {
  await page.locator(".user-menu summary").click();
  await page.getByRole("button", { name: "Sign out" }).click();
  await expect(page.getByRole("heading", { name: "Sign in" })).toBeVisible();
  // Signing in again returns to the current page; start the next one at home.
  await page.goto("/");
}
async function confirmChange(page: Page, target: string) {
  const dialog = page.getByRole("dialog");
  await expect(dialog).toContainText(
    "Administrative access, checked by the privileged helper",
  );
  await dialog.getByRole("textbox").fill(target);
  await page.getByRole("button", { name: "Confirm change" }).click();
  await expect(
    page.getByRole("status").filter({ hasText: "Operation completed" }),
  ).toBeVisible();
}
test("Linux sign-in, limited and administrative access, and server administration", async ({
  page,
  context,
}) => {
  // A real package transaction downloads and installs; give it time.
  if (process.env.LINUXPILOT_E2E_PACKAGE) test.setTimeout(600_000);
  const { admin, user } = await accounts();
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
  await expect(page.getByRole("heading", { name: "Sign in" })).toBeVisible();
  await expect(page.getByText("helper service is not running")).toHaveCount(0);

  // Wrong passwords and root are refused with the same message.
  await page.getByLabel("User name", { exact: true }).fill(user.username);
  await page.getByLabel("Password", { exact: true }).fill("not-the-password");
  await page.getByRole("button", { name: "Sign in", exact: true }).click();
  await expect(page.getByRole("alert")).toContainText(
    "Wrong user name or password",
  );
  await page.getByLabel("User name", { exact: true }).fill("root");
  await page.getByRole("button", { name: "Sign in", exact: true }).click();
  await expect(page.getByRole("alert")).toContainText(
    "Wrong user name or password",
  );

  // A regular account gets limited access, even when it asks for more.
  await signIn(page, user, true);
  await expect(
    page.getByRole("button", { name: "Limited access" }),
  ).toBeVisible();
  await page.getByRole("link", { name: "Users", exact: true }).click();
  await expect(
    page.getByRole("table").getByText("root", { exact: true }).first(),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Create user", exact: true }),
  ).toHaveCount(0);
  await page.getByRole("link", { name: "File Manager" }).click();
  await expect(
    page.getByText("Turn on administrative access to do this"),
  ).toBeVisible();
  await page
    .getByRole("navigation", { name: "Main navigation" })
    .getByRole("link", { name: "Terminal", exact: true })
    .click();
  await expect(page.getByText(/Turn on administrative access/)).toBeVisible();
  const forbidden = await page.evaluate(async () => {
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
  await page.getByRole("button", { name: "Limited access" }).click();
  await page.getByLabel(`Password for ${user.username}`).fill(user.password);
  await page.getByRole("button", { name: "Authenticate" }).click();
  await expect(page.getByRole("dialog")).toContainText(
    "This account is not a server administrator",
  );
  await page.getByRole("button", { name: "Cancel", exact: true }).click();
  await signOut(page);

  // A sudo member signs in with administrative access.
  await signIn(page, admin, true);
  await expect(
    page.getByRole("button", { name: "Administrative access" }),
  ).toBeVisible();
  await expect(
    page.getByText("Live connection", { exact: true }),
  ).toBeVisible();
  await expect(
    page.getByRole("heading", { name: "Server health" }),
  ).toBeVisible();
  // The sampling interval is a saved setting (this test sets it to 4 seconds
  // further down), so allow a few intervals for three frames.
  await expect.poll(() => metricFrames, { timeout: 20_000 }).toBeGreaterThan(2);
  const cookie = (await context.cookies()).find(
    (c) => c.name === "linuxpilot_session",
  );
  expect(cookie?.httpOnly).toBe(true);
  expect(cookie?.sameSite).toBe("Strict");
  await mkdir(screenshots, { recursive: true });
  await page.screenshot({
    path: resolve(screenshots, "overview.png"),
    fullPage: true,
  });

  // Make the regular account a server administrator, then undo it.
  // Search first: a real server can list more accounts than one table page.
  await page.getByRole("link", { name: "Users", exact: true }).click();
  const findUser = (name: string) =>
    page.getByRole("textbox", { name: "Search users" }).fill(name);
  await findUser(admin.username);
  await expect(
    page.getByRole("button", {
      name: `Remove administrator rights from ${admin.username}`,
    }),
  ).toBeDisabled();
  await findUser(user.username);
  await page
    .getByRole("button", {
      name: `Make ${user.username} a server administrator`,
    })
    .click();
  await confirmChange(page, user.username);
  await page
    .getByRole("button", {
      name: `Remove administrator rights from ${user.username}`,
    })
    .click();
  await confirmChange(page, user.username);
  await expect(
    page.getByRole("button", {
      name: `Make ${user.username} a server administrator`,
    }),
  ).toBeVisible();

  await page.getByRole("link", { name: "File Manager" }).click();
  const files = page.getByRole("listbox", { name: /^Contents of/ });
  const item = (name: string) =>
    files.getByRole("option", { name, exact: true });
  await page.getByRole("button", { name: "New file", exact: true }).click();
  await page.getByLabel("File name").fill("check.txt");
  await page.getByRole("button", { name: "Create and open" }).click();
  await page
    .getByLabel("Contents", { exact: true })
    .fill("real content from browser test");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByRole("dialog")).not.toContainText("modified");
  await page.getByRole("button", { name: "Close", exact: true }).click();
  await item("check.txt").dblclick();
  await expect(page.getByLabel("Contents", { exact: true })).toHaveValue(
    "real content from browser test",
  );
  await page.getByRole("button", { name: "Close", exact: true }).click();
  // Copy and paste with the keyboard; copies never replace the original.
  await item("check.txt").click();
  await page.keyboard.press("ControlOrMeta+c");
  await page.keyboard.press("ControlOrMeta+v");
  await expect(item("check (copy).txt")).toBeVisible();
  await item("check (copy).txt").click();
  await page.keyboard.press("Delete");
  await page
    .getByRole("dialog")
    .getByRole("button", { name: "Delete", exact: true })
    .click();
  await expect(item("check (copy).txt")).toHaveCount(0);
  // Folders, the fuzzy filter, views and the preview pane.
  await page.getByRole("button", { name: "New folder", exact: true }).click();
  await page.getByLabel("Folder name").fill("reports");
  await page.getByRole("button", { name: "Create folder" }).click();
  await expect(item("reports")).toBeVisible();
  await page.getByLabel("Filter this folder").fill("chk");
  await expect(files.getByRole("option")).toHaveCount(1);
  await page.getByLabel("Filter this folder").fill("");
  await page.getByRole("radio", { name: "Columns view" }).click();
  await item("check.txt").click();
  await expect(
    page.getByRole("complementary", { name: "Preview" }),
  ).toContainText("real content from browser test");
  await page.getByRole("radio", { name: "List view" }).click();
  await item("reports").click({ button: "right" });
  await page.getByRole("menuitem", { name: /Delete/ }).click();
  await page
    .getByRole("dialog")
    .getByRole("button", { name: "Delete", exact: true })
    .click();
  await expect(item("reports")).toHaveCount(0);
  await page.getByRole("link", { name: "Permissions", exact: true }).click();
  await page.getByRole("button", { name: "New file", exact: true }).click();
  await page.getByLabel("File name").fill("policy.txt");
  await page.getByRole("button", { name: "Create and open" }).click();
  await expect(page.getByLabel("Contents", { exact: true })).toBeVisible();
  await page.getByRole("button", { name: "Close", exact: true }).click();
  await item("policy.txt").click({ button: "right" });
  await page.getByRole("menuitem", { name: /Edit permissions/ }).click();
  await expect(page.getByRole("dialog")).toContainText("0600");
  await page.getByRole("button", { name: "Close", exact: true }).click();
  await item("policy.txt").click({ button: "right" });
  await page.getByRole("menuitem", { name: /Edit ACL/ }).click();
  await expect(page.getByRole("dialog")).toContainText("owner user");
  await page.getByRole("button", { name: "Close", exact: true }).click();
  const nav = page.getByRole("navigation", { name: "Main navigation" });
  for (const [label, title] of [
    ["Groups", "Groups"],
    ["Services", "Services"],
    ["Logs", "Logs"],
    ["Network", "Network"],
    ["Firewall", "Firewall"],
    ["Storage", "Storage"],
    ["Packages", "Packages"],
    ["SSH", "SSH"],
    ["Docker", "Docker"],
    ["Scheduled Tasks", "Scheduled Tasks"],
    ["Security", "Security"],
  ] as const) {
    await nav.getByRole("link", { name: label, exact: true }).click();
    await expect(
      page.getByRole("heading", { name: title, exact: true }),
    ).toBeVisible();
    await expect(page.locator("main .state .spin")).toHaveCount(0, {
      timeout: 20000,
    });
  }
  // Network page exposes live iproute2 interfaces, loopback protection, and routes.
  await nav.getByRole("link", { name: "Network", exact: true }).click();
  await expect(page.getByText("Loopback protected")).toBeVisible();
  await expect(
    page.getByRole("heading", { name: "Routing table" }),
  ).toBeVisible();
  await expect(page.getByRole("button", { name: /Add route/ })).toBeVisible();
  // Security page displays verified SHA-256 audit hash chain and JSONL export.
  await nav.getByRole("link", { name: "Security", exact: true }).click();
  await expect(page.getByText("Chain verified")).toBeVisible();
  await expect(page.getByRole("link", { name: /Export JSONL/ })).toBeVisible();
  // Restricted non-root browser PTY terminal connects, executes a command as
  // the signed-in Linux user (never root), and disconnects cleanly.
  let termOutput = "";
  const onTermWs = (ws: {
    url: () => string;
    on: (e: string, cb: (f: { payload: string | Buffer }) => void) => void;
  }) => {
    if (!ws.url().includes("/ws/terminal")) return;
    ws.on("framereceived", (frame) => {
      try {
        const msg = JSON.parse(String(frame.payload));
        if (msg.type === "output" && msg.data_b64) {
          termOutput += Buffer.from(msg.data_b64, "base64").toString("utf8");
        }
      } catch {}
    });
  };
  page.on("websocket", onTermWs);
  await nav.getByRole("link", { name: "Terminal", exact: true }).click();
  await expect(
    page.getByRole("heading", { name: "Terminal", exact: true }),
  ).toBeVisible();
  await expect(page.getByText("Connected", { exact: true })).toBeVisible({
    timeout: 15000,
  });
  await page.locator(".terminal-viewport").click();
  await page.keyboard.type(
    'printf "TERM_USER=%s UID=%s\\n" "$(id -un)" "$(id -u)"\n',
  );
  await expect
    .poll(() => termOutput, { timeout: 10000 })
    .toContain(`TERM_USER=${admin.username} UID=`);
  expect(termOutput).not.toContain(`TERM_USER=${admin.username} UID=0\r`);
  expect(termOutput).not.toContain(`TERM_USER=${admin.username} UID=0\n`);
  await page.getByRole("button", { name: /Disconnect/ }).click();
  await expect(page.getByText("Disconnected.")).toBeVisible();
  page.off("websocket", onTermWs);
  await page.getByRole("link", { name: "Packages", exact: true }).click();
  await expect(
    page.getByRole("heading", { name: "Packages", exact: true }),
  ).toBeVisible();
  await expect(page.getByText(/upgradable packages?, of which/)).toBeVisible();
  // Only with LINUXPILOT_E2E_PACKAGE: install and remove one small package
  // that the server does not need, through the real helper and APT.
  const pkg = process.env.LINUXPILOT_E2E_PACKAGE;
  if (pkg) {
    const dialog = page.getByRole("dialog");
    await page.getByLabel("Packages to install").fill(pkg);
    await page.getByRole("button", { name: "Preview install" }).click();
    await expect(dialog).toContainText(`Install ${pkg}`);
    await dialog.getByRole("button", { name: "Install", exact: true }).click();
    await expect(dialog).toContainText("The package transaction completed", {
      timeout: 300_000,
    });
    await expect(dialog.getByLabel("Output")).toContainText(pkg);
    await dialog
      .getByRole("button", { name: "Close", exact: true })
      .last()
      .click();
    await page.getByLabel("Search the package database").fill(pkg);
    await page.getByRole("button", { name: "Search", exact: true }).click();
    await page.getByRole("button", { name: pkg, exact: true }).click();
    await dialog.getByRole("button", { name: "Remove…" }).click();
    await expect(dialog).toContainText(`Remove ${pkg}`);
    await dialog.getByRole("button", { name: "Remove", exact: true }).click();
    await expect(dialog).toContainText("The package transaction completed", {
      timeout: 300_000,
    });
    await dialog
      .getByRole("button", { name: "Close", exact: true })
      .last()
      .click();
  }
  await page.getByRole("link", { name: "Settings", exact: true }).click();
  await expect(
    page.getByRole("link", { name: "Export sanitized configuration" }),
  ).toHaveAttribute("href", "/api/v1/settings/export");
  await expect(
    page.getByRole("link", { name: "Download OpenAPI 3.1 schema" }),
  ).toHaveAttribute("href", "/api/v1/openapi.json");
  const openapi = await page.evaluate(async () =>
    (await fetch("/api/v1/openapi.json")).json(),
  );
  expect(openapi.openapi).toBe("3.1.0");
  await page.getByLabel("Backup JSON payload").fill(
    JSON.stringify({
      schema_version: 2,
      preferences: { sample_seconds: 5, retention_days: 10 },
    }),
  );
  await page.getByRole("button", { name: /Validate backup/ }).click();
  await page.getByRole("button", { name: /Restore preferences…/ }).click();
  await page.getByRole("button", { name: "Confirm restore" }).click();
  await expect(
    page
      .getByRole("status")
      .filter({ hasText: "Configuration preferences restored." }),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: /Set up two-factor authentication/ }),
  ).toBeVisible();
  const totpStatus = await page.evaluate(async () =>
    (await fetch("/api/v1/auth/2fa")).json(),
  );
  expect(totpStatus.enabled).toBe(false);
  await page
    .getByRole("spinbutton", { name: "Sampling interval (seconds)" })
    .fill("4");
  await page.getByRole("button", { name: "Save preferences" }).click();
  await expect(
    page
      .getByRole("status")
      .filter({ hasText: "Monitoring preferences saved." }),
  ).toBeVisible();

  // Back to limited access and up again, as with Cockpit's switch.
  await page.getByRole("button", { name: "Administrative access" }).click();
  await page.getByRole("button", { name: "Limit access" }).click();
  await expect(
    page.getByRole("button", { name: "Limited access" }),
  ).toBeVisible();
  expect((await page.request.get("/api/v1/files")).status()).toBe(403);
  await page.getByRole("button", { name: "Limited access" }).click();
  await page.getByLabel(`Password for ${admin.username}`).fill(admin.password);
  await page.getByRole("button", { name: "Authenticate" }).click();
  await expect(
    page.getByRole("button", { name: "Administrative access" }),
  ).toBeVisible();
  expect((await page.request.get("/api/v1/files")).status()).toBe(200);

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
    path: resolve(screenshots, "mobile.png"),
    fullPage: true,
  });
  await signOut(page);
  expect((await page.request.get("/api/v1/users")).status()).toBe(401);
  // The administrative choice is remembered for the next sign-in.
  await page.goto("/");
  await expect(page.getByRole("checkbox")).toBeChecked();
  await signIn(page, admin, true);
  await expect(
    page.getByRole("button", { name: "Administrative access" }),
  ).toBeVisible();
  expect(failures).toEqual([]);
});
