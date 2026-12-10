#!/usr/bin/env bash
set -euo pipefail
[[ $# == 1 && -f "$1" && "$1" == *.deb ]] || { echo 'Usage: sudo scripts/install.sh /path/to/reviewed-linuxpilot.deb' >&2; exit 1; }
[[ $(id -u) == 0 ]] || { echo 'Package installation requires an OS administrator.' >&2; exit 1; }
apt-get install -- "$(realpath "$1")"
systemctl start linuxpilot-helper.service linuxpilot.service
cat <<'MSG'
Open http://127.0.0.1:8080 through a local connection or SSH tunnel and sign in
with a Linux account. Members of the sudo group can turn on administrative access
(add one with: adduser NAME sudo). Controllable services are listed in
/etc/linuxpilot/helper.toml.
MSG
