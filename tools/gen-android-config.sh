#!/bin/sh
# Compatibility entry; build policy belongs to femacs-build.
set -eu
cd "$(dirname "$0")/.."
exec cargo run -q -p femacs-build -- android config "$@"
