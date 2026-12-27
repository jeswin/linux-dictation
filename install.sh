#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
bin="$HOME/.local/bin/linux-dictation"
data="$HOME/.local/share/linux-dictation"
cfg="$HOME/.config/linux-dictation"
desktop="$HOME/.config/autostart/linux-dictation.desktop"
launcher="$HOME/.local/share/applications/linux-dictation.desktop"
shortcut() {
    if [[ ${XDG_CURRENT_DESKTOP:-} == *GNOME* || -f $cfg/mute.json ]]; then
        /usr/bin/python3 shortcut.py "$@"
    else
        echo "Bind '$bin toggle' to your microphone key in desktop shortcut settings."
    fi
}
case ${1:-} in
    --apply) shortcut; exit ;;
    --uninstall)
        shortcut --remove
        "$bin" quit 2>/dev/null || true
        rm -f "$bin" "$desktop" "$launcher" "$data/whisper-cli" "$data/model.bin"
        exit ;;
    ""|--keychron) ;;
    *) echo "Usage: ./install.sh [--keychron|--apply|--uninstall]"; exit 1 ;;
esac
if [[ $EUID == 0 ]]; then echo "Run as your desktop user."; exit 1; fi
# A terminal opened before rustup ran won't have Cargo on PATH yet.
if ! command -v cargo >/dev/null; then
    export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
fi
command -v cargo >/dev/null || { echo "Cargo not found. Install Rust or add Cargo to PATH." >&2; exit 1; }
cargo --version

missing=()
for tool in cc g++ make; do
    if ! command -v "$tool" >/dev/null; then
        missing+=(build-essential)
        break
    fi
done
command -v cmake >/dev/null || missing+=(cmake)
command -v curl >/dev/null || missing+=(curl)
[ -x /usr/bin/python3 ] || missing+=(python3)
if ! command -v pw-record >/dev/null || ! command -v pw-dump >/dev/null; then
    missing+=(pipewire-bin)
fi
command -v notify-send >/dev/null || missing+=(libnotify-bin)
if [[ -z ${WAYLAND_DISPLAY:-} ]]; then
    command -v xdotool >/dev/null || missing+=(xdotool)
elif [[ ${XDG_CURRENT_DESKTOP:-} != *GNOME* ]]; then
    command -v wtype >/dev/null || missing+=(wtype)
fi
if [[ ${XDG_CURRENT_DESKTOP:-} == *GNOME* ]]; then
    /usr/bin/python3 -c 'from gi.repository import Gio' 2>/dev/null || missing+=(python3-gi)
fi
if (( ${#missing[@]} )); then
    if ! command -v apt-get >/dev/null; then
        echo "Install the missing dependencies: ${missing[*]}" >&2
        exit 1
    fi
    sudo apt-get update
    sudo apt-get install -y "${missing[@]}"
fi
mkdir -p "$(dirname "$bin")" "$data" "$cfg" "$(dirname "$desktop")" "$(dirname "$launcher")"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
fetch() {
    curl --fail --location --retry 3 --output "$2" "$1"
    echo "$3  $2" | sha256sum --check
}
cargo build --release --locked
if [[ ! -x $data/whisper-cli ]] || ! "$data/whisper-cli" --version 2>&1 | grep -qF '1.9.6'; then
    fetch https://codeload.github.com/ggml-org/whisper.cpp/tar.gz/refs/tags/v1.9.6 "$tmp/source.tar.gz" 7ab15dc88022d2425ad94dcffd8abbf1b6d7018089b4e48d6b40780738e0b445
    tar xf "$tmp/source.tar.gz" -C "$tmp" --strip-components=1
    cmake -S "$tmp" -B "$tmp/build" -DBUILD_SHARED_LIBS=OFF -DWHISPER_BUILD_TESTS=OFF -DCMAKE_BUILD_TYPE=Release
    cmake --build "$tmp/build" --target whisper-cli -j4
    install "$tmp/build/bin/whisper-cli" "$data/whisper-cli"
fi
if [[ ! -s $data/model.bin ]]; then
    fetch https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.en.bin "$tmp/model.bin" a03779c86df3323075f5e796cb2ce5029f00ec8869eee3fdfb897afe36c6d002
    install -m644 "$tmp/model.bin" "$data/model.bin"
fi
install "${CARGO_TARGET_DIR:-target}/release/linux-dictation" "$bin"
/usr/bin/python3 configure.py "$@"
cat > "$desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Linux Dictation
Exec="$bin"
Icon=audio-input-microphone
Terminal=false
DESKTOP
install -m644 "$desktop" "$launcher"
shortcut
if "$bin" quit 2>/dev/null; then sleep 1; fi
exec ./run.sh
