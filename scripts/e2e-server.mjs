// Browser tests sign in with real Linux accounts through PAM, exactly like a
// user would. That needs the privileged helper running as root and two
// disposable Linux accounts, so this script changes the host it runs on:
//   - creates lp-e2e-admin (in sudo) and lp-e2e-user with random passwords,
//   - installs /etc/pam.d/linuxpilot if it is missing,
//   - runs the helper from target/debug with a policy under /run/linuxpilot-e2e,
// and removes all of it again on exit. Run it only on a disposable machine or
// CI runner with passwordless sudo, and opt in with LINUXPILOT_E2E_SYSTEM=1.
import { mkdir, rm, writeFile } from "node:fs/promises";
import { existsSync } from "node:fs";
import { resolve } from "node:path";
import { spawn, execFileSync } from "node:child_process";
import { randomBytes } from "node:crypto";

if (process.env.LINUXPILOT_E2E_SYSTEM !== "1") {
  console.error(
    "Refusing to start: browser tests create Linux accounts and run the root helper.\n" +
      "Run them on a disposable machine with LINUXPILOT_E2E_SYSTEM=1 and passwordless sudo.",
  );
  process.exit(1);
}
const root = resolve(import.meta.dirname, "..");
const runtime = resolve(root, "var/e2e");
const system = "/run/linuxpilot-e2e";
const files = "/srv/linuxpilot-e2e/files";
const pam = "/etc/pam.d/linuxpilot";
const accounts = {
  admin: { username: "lp-e2e-admin", password: randomBytes(18).toString("base64url") },
  user: { username: "lp-e2e-user", password: randomBytes(18).toString("base64url") },
};
const sudo = (args, input) =>
  execFileSync("sudo", ["-n", ...args], { input, stdio: [input ? "pipe" : "ignore", "inherit", "inherit"] });
const quiet = (args) => {
  try {
    execFileSync("sudo", ["-n", ...args], { stdio: "ignore" });
  } catch {}
};
let installedPam = false;
const children = [];
function cleanup() {
  for (const child of children) {
    if (child.exitCode === null) {
      try {
        child.kill("SIGTERM");
      } catch {}
    }
  }
  quiet(["pkill", "-TERM", "-f", "/srv/linuxpilot-e2e/linuxpilot-helper"]);
  for (const { username } of Object.values(accounts)) quiet(["userdel", "--remove", username]);
  quiet(["rm", "-rf", system, "/srv/linuxpilot-e2e"]);
  if (installedPam) quiet(["rm", "-f", pam]);
}
for (const signal of ["SIGINT", "SIGTERM"])
  process.on(signal, () => {
    cleanup();
    process.exit(0);
  });

cleanup();
await rm(runtime, { recursive: true, force: true });
await mkdir(runtime, { recursive: true, mode: 0o700 });

if (!existsSync(pam)) {
  sudo(["install", "-m", "0644", resolve(root, "packaging/pam/linuxpilot"), pam]);
  installedPam = true;
}
// The helper refuses a file root whose parents are not root-owned.
// Install the helper binary under /srv/linuxpilot-e2e (0755, executable FS) so
// user-dropped workers (--fs-worker, --signal-worker) can exec it even when the
// checkout sits inside a 0750 home directory (Ubuntu 24.04 default).
const skel = "/srv/linuxpilot-e2e/empty-skel";
const helperBin = "/srv/linuxpilot-e2e/linuxpilot-helper";
sudo(["install", "-d", "-m", "0755", "-o", "root", "-g", "root", system, "/srv/linuxpilot-e2e", skel]);
sudo(["install", "-d", "-m", "0700", "-o", String(process.getuid()), "-g", String(process.getgid()), files]);
sudo(["install", "-m", "0755", "-o", "root", "-g", "root", resolve(root, "target/debug/linuxpilot-helper"), helperBin]);
for (const [role, { username, password }] of Object.entries(accounts)) {
  // Use an empty skeleton and --no-log-init so useradd never copies large CI
  // runner /etc/skel trees or stalls initializing sparse lastlog/faillog files.
  sudo(["useradd", "--create-home", "--no-log-init", "--skel", skel, "--shell", "/bin/bash", "--", username]);
  sudo(["chpasswd"], `${username}:${password}\n`);
  if (role === "admin") sudo(["gpasswd", "--add", username, "sudo"]);
}
const policy = `api_uid = ${process.getuid()}\nfile_root = "${files}"\nsocket = "${system}/helper.sock"\n`;
const policyTmp = resolve(runtime, "helper.toml");
await writeFile(policyTmp, policy, { mode: 0o600 });
sudo(["install", "-m", "0600", "-o", "root", "-g", "root", policyTmp, `${system}/helper.toml`]);
await rm(policyTmp, { force: true });

const helper = spawn("sudo", ["-n", helperBin, `${system}/helper.toml`], {
  stdio: "inherit",
});
children.push(helper);
for (let i = 0; i < 50 && !existsSync(`${system}/helper.sock`); i++) await new Promise((r) => setTimeout(r, 100));
if (!existsSync(`${system}/helper.sock`)) {
  console.error("The helper did not start");
  cleanup();
  process.exit(1);
}

await writeFile(resolve(runtime, "accounts.json"), JSON.stringify(accounts), { mode: 0o600 });
const quote = (v) => JSON.stringify(v);
await writeFile(
  resolve(runtime, "config.toml"),
  `bind = "127.0.0.1:8085"\npublic_origin = "http://127.0.0.1:8085"\ndata_dir = ${quote(resolve(runtime, "data"))}\nfile_root = ${quote(files)}\nweb_dir = ${quote(resolve(root, "frontend/dist"))}\nhelper_socket = ${quote(`${system}/helper.sock`)}\nsample_seconds = 2\n`,
  { mode: 0o600 },
);
const api = spawn(resolve(root, "target/debug/linuxpilot"), ["--config", resolve(runtime, "config.toml")], {
  cwd: root,
  stdio: "inherit",
});
children.push(api);
api.on("exit", (code) => {
  cleanup();
  process.exit(code ?? 0);
});
