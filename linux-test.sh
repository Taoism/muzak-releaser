#!/bin/bash
# Linux smoke test: release a copy of the Windows test folder with the CLI,
# then render the GUI headless (xvfb) and save a screenshot.
set -eo pipefail
bin="$HOME/build/muzak-releaser/target/release"
src="$1"
work="$HOME/build/mp3r-test"
mkdir -p "$work"
cp -r "$src" "$work/"
name="$(basename "$src")"
export MUZAK_RELEASER_CONFIG="$work/cfg.toml"
printf 'group = "TEST"\nurl = "https://example.org"\n' > "$MUZAK_RELEASER_CONFIG"
"$bin/muzak-releaser" release "$work/$name" --source WEB --label "Läbel" | tail -3
cd "$work"
rel="$(ls -d Another_Artist-* | head -1)"
ls "$rel"
"$bin/muzak-releaser" verify "$rel"/*.sfv
if command -v xvfb-run >/dev/null; then
  echo "theme = \"Dark\"" >> "$MUZAK_RELEASER_CONFIG"
  timeout 12 xvfb-run -a -s "-screen 0 1400x900x24" bash -c "\"$bin/muzak-releaser-gui\" \"$work/$rel\" --tab nfo & sleep 8; import -window root \"$work/gui.png\" 2>/dev/null || xwd -root -silent | convert xwd:- \"$work/gui.png\" 2>/dev/null; kill %1" || true
  ls -la "$work/gui.png" 2>/dev/null || echo "no screenshot tool"
else
  echo "xvfb-run not installed: GUI not started"
fi
