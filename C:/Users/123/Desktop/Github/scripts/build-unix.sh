#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
cargo build --release --locked
mkdir -p dist
name="lumen-$(uname -s | tr "[:upper:]" "[:lower:]")-$(uname -m)"
cp target/release/lumen "dist/$name"
chmod +x "dist/$name"
ls -lh "dist/$name"
