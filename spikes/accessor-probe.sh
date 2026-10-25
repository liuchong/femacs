#!/bin/sh
# Compatibility entry; probe policy is owned by femacs-build.
set -eu
cd "$(dirname "$0")/.."
exec cargo run -q -p femacs-build -- audit-probe accessor "$@"
