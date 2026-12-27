#!/usr/bin/env bash
# Run with dbus-run-session -- bash tests/smoke.sh after cargo build.
set -eu
export HOME=$(mktemp -d)
export XDG_RUNTIME_DIR=$HOME WAYLAND_DISPLAY=test PATH="$HOME:$PATH"
export GSETTINGS_BACKEND=keyfile XDG_CURRENT_DESKTOP=GNOME XDG_CONFIG_HOME="$HOME/.config"
unset DBUS_STARTER_ADDRESS
trap 'if [[ -n ${pid:-} ]]; then kill "$pid" 2>/dev/null || true; fi; rm -rf "$HOME"' EXIT
app=target/debug/linux-dictation
data="$HOME/.local/share/linux-dictation"
mkdir -p "$data" "$HOME/.config/linux-dictation"
cat > "$HOME/pw-dump" <<'SH'
#!/bin/sh
echo '[{"type":"PipeWire:Interface:Node","info":{"props":{"media.class":"Audio/Source","alsa.card_name":"Realtek Audio USB","node.name":"alsa_input.usb-test.analog-stereo"}}}]'
SH
chmod +x "$HOME/pw-dump"
/usr/bin/python3 configure.py
grep -Fx alsa_input.usb-test.analog-stereo "$HOME/.config/linux-dictation/microphone"
echo XF86AudioMicMute > "$HOME/.config/linux-dictation/hotkey"
./install.sh --apply
grep -F 'mic-mute-static=[]' "$HOME/.config/glib-2.0/settings/keyfile"
echo '<Control><Alt>d' > "$HOME/.config/linux-dictation/hotkey"
./install.sh --apply
grep -F "mic-mute-static=['XF86AudioMicMute']" "$HOME/.config/glib-2.0/settings/keyfile"
echo '<Super>c' > "$HOME/.config/linux-dictation/hotkey"
./install.sh --apply
grep -F "binding='<Super>c'" "$HOME/.config/glib-2.0/settings/keyfile"

# Use a fake wtype to capture keystrokes without touching a real desktop.
export XDG_CURRENT_DESKTOP=sway
cat > "$HOME/pw-record" <<'PY'
#!/usr/bin/python3
import os, signal, sys
with open(os.path.expanduser("~/args"), "w") as args:
    print(*sys.argv[1:], file=args, sep="\n")
voice = b'\x00\x04' * 16000
sys.stdout.buffer.write(voice + bytes(16000) + voice)
sys.stdout.buffer.flush()
signal.pause()
PY
printf '#!/bin/sh\nprintf "%%s" "$2" >> "$HOME/result"\n' > "$HOME/wtype"
printf '#!/bin/sh\necho "$@" >> "$HOME/notifications"\n' > "$HOME/notify-send"
cat > "$data/whisper-cli" <<'SH'
#!/bin/sh
cat >/dev/null
sleep .2
printf ' Test\nphrase. '
SH
chmod +x "$HOME"/{pw-record,wtype,notify-send} "$data/whisper-cli"
wait_for_text() {
    for i in {1..100}; do
        if grep -Fxq "$1" "$HOME/result" 2>/dev/null; then return 0; fi
        sleep .05
    done
    echo "Did not receive $1" >&2
    exit 1
}
tray_property() {
    busctl --user get-property "org.kde.StatusNotifierItem-$pid-1" \
        /StatusNotifierItem org.kde.StatusNotifierItem "$1"
}
"$app" 2>"$HOME/tray.log" &
pid=$!
sleep .5
test "$(tray_property IconName)" = 's "audio-input-microphone"'
# A failed start must stay silent too.
echo 123 > "$HOME/.config/linux-dictation/microphone"
"$app" toggle
for i in {1..50}; do
    if grep -q 'Use one PipeWire source name' "$HOME/tray.log"; then break; fi
    sleep .05
done
grep -q 'Use one PipeWire source name' "$HOME/tray.log"
echo alsa_input.usb-test.iec958-stereo > "$HOME/.config/linux-dictation/microphone"
"$app" toggle
sleep .1
"$app" cancel
sleep .5
test ! -e "$HOME/result"
grep -Fx -- '--target=alsa_input.usb-test.analog-stereo' "$HOME/args"
echo default > "$HOME/.config/linux-dictation/microphone"
/usr/bin/python3 configure.py
grep -Fx default "$HOME/.config/linux-dictation/microphone"
"$app" toggle
wait_for_text 'Test phrase.'
test "$(tray_property IconName)" = 's ""'
tray_property IconPixmap | grep -qF '255 255 52 63'
if grep -q -- '--target=' "$HOME/args"; then exit 1; fi
"$app" toggle
wait_for_text 'Test phrase. Test phrase.'
mkdir -p "$HOME/.local/bin"
ln -s "$PWD/$app" "$HOME/.local/bin/linux-dictation"
./quit.sh
wait "$pid"
pid=
./quit.sh | grep -F 'not running'
test ! -e "$HOME/notifications"
