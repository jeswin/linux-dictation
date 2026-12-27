#!/usr/bin/env bash
set -euo pipefail
: "${XDG_RUNTIME_DIR:?Run this from your desktop session}"
lock="$XDG_RUNTIME_DIR/linux-dictation.lock"
if [[ ! -e $lock ]] || flock -n "$lock" true; then
    echo "Linux Dictation is not running."
    exit 0
fi
"$HOME/.local/bin/linux-dictation" quit
if ! flock -w 5 "$lock" true; then
    echo "Linux Dictation did not exit within five seconds." >&2
    exit 1
fi
echo "Linux Dictation stopped."
