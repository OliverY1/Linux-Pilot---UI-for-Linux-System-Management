#!/usr/bin/env bash
set -euo pipefail

# Explicit opt-in disposable VM integration harness for LinuxPilot's helper.
# NEVER run this script against a production or developer workstation host.
if [[ "${LINUXPILOT_DISPOSABLE_VM_TEST:-}" != "YES_DISPOSABLE" || "${1:-}" != "--confirm-disposable-host" ]]; then
    cat >&2 <<'EOF'
Refusing to execute privileged OS mutation tests.
This harness creates/modifies/deletes OS fixture accounts, groups, and processes.
Run ONLY inside a disposable VM snapshot with:
  sudo LINUXPILOT_DISPOSABLE_VM_TEST=YES_DISPOSABLE scripts/disposable-privileged-test.sh --confirm-disposable-host
EOF
    exit 2
fi

if [[ "$(id -u)" -ne 0 ]]; then
    echo "Privileged integration harness must run as root inside a disposable VM." >&2
    exit 1
fi

cd "$(dirname "$0")/.."
HELPER_BIN="${HELPER_BIN:-target/debug/linuxpilot-helper}"
if [[ ! -x "$HELPER_BIN" ]]; then
    echo "Build the helper binary first: cargo build -p linuxpilot-helper" >&2
    exit 1
fi

STAGE=$(mktemp -d /run/linuxpilot-disposable-XXXX)
chmod 0755 "$STAGE"
chown root:root "$STAGE"
mkdir -p "$STAGE/files"
chmod 0750 "$STAGE/files"

SUFFIX="$(tr -dc 'a-z0-9' </dev/urandom | head -c 6)"
FIX_USER="lpfix_${SUFFIX}"
FIX_GROUP="lpgrp_${SUFFIX}"
POLICY="$STAGE/helper.toml"
HELPER_PID=""

cleanup() {
    set +e
    [[ -n "$HELPER_PID" ]] && kill "$HELPER_PID" 2>/dev/null
    userdel --remove "$FIX_USER" 2>/dev/null || true
    groupdel "$FIX_GROUP" 2>/dev/null || true
    rm -rf "$STAGE"
}
trap cleanup EXIT

API_UID=$(id -u nobody)
ACTOR_OK="00000000-0000-4000-8000-000000000001"
ACTOR_NO="00000000-0000-4000-8000-000000000002"

cat >"$POLICY" <<EOF
api_uid = $API_UID
file_root = "$STAGE/files"
services = []

[[grants]]
actor = "$ACTOR_OK"
permissions = [
  "users.create",
  "users.modify",
  "users.delete",
  "groups.manage",
  "permissions.manage",
  "processes.manage",
  "services.manage",
]
EOF
chmod 0600 "$POLICY"
chown root:root "$POLICY"

echo "Policy created at $POLICY for fixture user $FIX_USER and group $FIX_GROUP."
echo "Note: start helper against $POLICY and verify IPC round-trips via API uid $API_UID."
"$HELPER_BIN" "$POLICY" &
HELPER_PID=$!
sleep 0.5

if ! kill -0 "$HELPER_PID" 2>/dev/null; then
    echo "Helper failed to stay active during disposable integration startup." >&2
    exit 1
fi

python3 - "$ACTOR_OK" "$ACTOR_NO" "$FIX_USER" "$FIX_GROUP" "$STAGE/files" "$API_UID" <<'PY'
import json, os, pwd, grp, socket, subprocess, sys, time

actor_ok, actor_no, fix_user, fix_group, files_dir, api_uid = sys.argv[1:7]
api_uid = int(api_uid)
sock_path = "/run/linuxpilot/helper.sock"

target_file = os.path.join(files_dir, "sample.txt")
with open(target_file, "w", encoding="utf-8") as fh:
    fh.write("disposable")
os.chown(target_file, api_uid, pwd.getpwuid(api_uid).pw_gid)

def send(actor, operation):
    payload = json.dumps({"actor": actor, "operation": operation}) + "\n"
    cmd = (
        "import os, socket, sys\n"
        "os.setgid(%d); os.setuid(%d)\n"
        "s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)\n"
        "s.connect(%r)\n"
        "s.sendall(sys.stdin.buffer.read())\n"
        "print(s.recv(65536).decode().strip())\n"
        % (pwd.getpwuid(api_uid).pw_gid, api_uid, sock_path)
    )
    out = subprocess.check_output(["python3", "-c", cmd], input=payload.encode(), text=True)
    return json.loads(out)

assert send(actor_no, {"operation": "create_user", "username": fix_user})["code"] == "os_grant_required"
assert send(actor_ok, {"operation": "create_user", "username": fix_user})["ok"]
assert send(actor_ok, {"operation": "create_group", "name": fix_group})["ok"]
assert send(actor_ok, {"operation": "group_member", "group": fix_group, "username": fix_user, "add": True})["ok"]
assert send(actor_ok, {"operation": "modify_user", "username": fix_user, "shell": "/bin/false", "comment": "Disposable fixture"})["ok"]
assert send(actor_ok, {"operation": "lock_user", "username": fix_user, "locked": True})["ok"]
assert send(actor_ok, {"operation": "lock_user", "username": fix_user, "locked": False})["ok"]
assert send(actor_ok, {"operation": "set_password", "username": fix_user, "password": "disposable-fixture-password"})["ok"]
assert send(actor_ok, {"operation": "chmod", "path": "sample.txt", "mode": 0o640})["ok"]
fix_pw = pwd.getpwnam(fix_user)
assert send(actor_ok, {"operation": "chown", "path": "sample.txt", "uid": fix_pw.pw_uid, "gid": grp.getgrnam(fix_group).gr_gid})["ok"]

assert not send(actor_ok, {"operation": "service", "name": "ssh.service", "action": "restart"})["ok"]
assert not send(actor_ok, {"operation": "lock_user", "username": "root", "locked": True})["ok"]

proc = subprocess.Popen(["/bin/sleep", "30"], user=fix_pw.pw_uid, group=fix_pw.pw_gid)
try:
    stat_txt = open(f"/proc/{proc.pid}/stat", encoding="utf-8").read().rsplit(")", 1)[1].split()
    ticks = int(stat_txt[19])
    btime = int([l.split()[1] for l in open("/proc/stat") if l.startswith("btime ")][0])
    start_time = btime + ticks // os.sysconf("SC_CLK_TCK")
    assert send(actor_ok, {"operation": "signal", "pid": proc.pid, "start_time": start_time, "signal": "terminate"})["ok"]
    proc.wait(timeout=5)
finally:
    if proc.poll() is None:
        proc.kill()

assert send(actor_ok, {"operation": "group_member", "group": fix_group, "username": fix_user, "add": False})["ok"]
assert send(actor_ok, {"operation": "delete_user", "username": fix_user, "remove_home": True})["ok"]
assert send(actor_ok, {"operation": "delete_group", "name": fix_group})["ok"]
print("Disposable privileged integration suite PASSED.")
PY

