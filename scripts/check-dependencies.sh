#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
# Keep rsa/sqlx-mysql absent from every active target dependency tree.
# See docs/dependency-review.md for dependency audit notes.
pilot_tree=$(cargo tree --workspace --locked --target all --prefix none --format '{p}')
if grep -qE '^(rsa|sqlx-mysql) v' <<<"$pilot_tree"; then
    echo 'RSA/MySQL became active in the dependency tree.' >&2
    exit 1
fi
# Yanked crates are withdrawn by their authors, usually for a defect.
cargo audit --deny yanked
