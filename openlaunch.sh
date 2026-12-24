#!/usr/bin/env sh
# OpenLaunch-TR launcher — keeps the terminal window open after the command
# finishes (useful when started from a desktop shortcut / double-click).
#
# Usage:
#   ./openlaunch.sh                  start the web GUI on 127.0.0.1:8080
#   ./openlaunch.sh repl             interactive terminal (stays open after exit)
#   ./openlaunch.sh <command> ...    run one CLI command, then pause
#   OPENLAUNCH_NO_PAUSE=1 ./openlaunch.sh brands   no final "Press Enter"
#
# The script looks for target/release/openlaunch-cli, then target/debug.

set -u
DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
BIN="$DIR/target/release/openlaunch-cli"
[ -x "$BIN" ] || BIN="$DIR/target/debug/openlaunch-cli"

pause() {
  if [ "${OPENLAUNCH_NO_PAUSE:-0}" != "1" ] && [ -t 0 ]; then
    printf '\nPress Enter to close...'
    read -r _ || true
  fi
}

if [ ! -x "$BIN" ]; then
  echo "openlaunch-cli not built yet; run: cargo build --release --offline --locked" >&2
  pause
  exit 1
fi

if [ "$#" -eq 0 ]; then
  "$BIN" web 127.0.0.1:8080
  rc=$?
  pause
  exit $rc
fi

"$BIN" "$@"
rc=$?
pause
exit $rc
