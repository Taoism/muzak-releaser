#!/bin/bash
# Build and test in a Linux (WSL) home folder copy of the source.
set -eo pipefail
dest="$HOME/build/muzak-releaser"
mkdir -p "$dest"
cd "$(dirname "$(readlink -f "$0")")"
tar --exclude=./target --exclude=./_ref -cf - . | tar -xf - -C "$dest"
cd "$dest"
cargo build --release 2>&1 | grep -E "^(error|warning)|-->|Finished" -A3
cargo test --release --lib 2>&1 | grep "test result"
ls -la target/release/muzak-releaser target/release/muzak-releaser-gui
ldd target/release/muzak-releaser-gui | awk '{print $1}' | tr '\n' ' '
