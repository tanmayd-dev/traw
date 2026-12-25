#!/usr/bin/env bash
set -euo pipefail

PREFIX="${PREFIX:-$HOME/.local}"
BINDIR="$PREFIX/bin"

cargo build --release
mkdir -p "$BINDIR"
install -m 755 target/release/traw "$BINDIR/traw"
echo "Installed traw to $BINDIR/traw"
