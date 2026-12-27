#!/usr/bin/python3
"""Create per-user defaults without changing system audio settings."""
import json
import subprocess
import sys
from pathlib import Path

config = Path.home() / ".config/linux-dictation"
config.mkdir(parents=True, exist_ok=True)


def detect_microphone():
    try:
        devices = json.loads(subprocess.check_output(["pw-dump"], timeout=5))
    except (OSError, subprocess.SubprocessError, ValueError) as error:
        print(f"Could not inspect PipeWire ({error}). Using the system default.", file=sys.stderr)
        return "default"
    matches = []
    for node in devices:
        if node.get("type") != "PipeWire:Interface:Node":
            continue
        props = node["info"]["props"]
        if (props.get("media.class") == "Audio/Source"
                and props.get("alsa.card_name") == "Realtek Audio USB"
                and props.get("node.name")):
            matches.append(props["node.name"])
    return matches[0] if len(matches) == 1 else "default"


def detect_hotkey():
    try:
        devices = Path("/proc/bus/input/devices").read_text(errors="replace")
    except OSError:
        devices = ""
    return "<Super>c" if "keychron k8" in devices.lower() else "XF86AudioMicMute"


hotkey = config / "hotkey"
if "--keychron" in sys.argv:
    hotkey.write_text("<Super>c\n")
elif not hotkey.exists():
    hotkey.write_text(detect_hotkey() + "\n")

mic = config / "microphone"
if not mic.exists():
    mic.write_text(detect_microphone() + "\n")
print("Shortcut:", hotkey.read_text().strip() or "disabled")
print("Microphone:", mic.read_text().strip() or "default")
