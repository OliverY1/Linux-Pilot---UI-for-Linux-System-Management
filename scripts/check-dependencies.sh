#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
# SQLx's Cargo.lock resolves unused optional MySQL dependencies. This reviewed
# exception is permitted ONLY while rsa/sqlx-mysql are absent from every active
# target dependency tree. Adding either driver makes this check fail closed.
# See docs/dependency-review.md before changing this guard or its exception.
pilot_tree=$(cargo tree --workspace --locked --target all --prefix none --format '{p}')
if printf '%s\n' "$pilot_tree" | rg -q '^(rsa|sqlx-mysql) v'; then
    echo 'RSA/MySQL became active. Remove the exception and review RUSTSEC-2023-0071.' >&2
    exit 1
fi
cargo audit --ignore RUSTSEC-2023-0071
