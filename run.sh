#!/usr/bin/env bash
set -euo pipefail
bin="$HOME/.local/bin/linux-dictation"
data="$HOME/.local/share/linux-dictation"
if [[ ! -x $bin || ! -x $data/whisper-cli || ! -s $data/model.bin ]]; then
    echo "Run ./install.sh first to install Linux Dictation and its speech model." >&2
    exit 1
fi
: "${XDG_RUNTIME_DIR:?Run this from your desktop session}"
lock="$XDG_RUNTIME_DIR/linux-dictation.lock"
if [[ -e $lock ]] && ! flock -n "$lock" true; then
    echo "Linux Dictation is already running."
    exit 0
fi
nohup "$bin" > "$data/tray.log" 2>&1 </dev/null &
pid=$!
sleep 1
if ! kill -0 "$pid" 2>/dev/null; then
    cat "$data/tray.log" >&2
    exit 1
fi
echo "Linux Dictation running. Settings: $HOME/.config/linux-dictation"
