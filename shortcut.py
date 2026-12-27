#!/usr/bin/python3
"""Register the configured accelerator with GNOME's media key service."""
import json
import shlex
import sys
from pathlib import Path
from gi.repository import Gio

root = Path.home() / ".config/linux-dictation"
backup = root / "mute.json"
schema = "org.gnome.settings-daemon.plugins.media-keys"
path = "/org/gnome/settings-daemon/plugins/media-keys/linux-dictation/"
media = Gio.Settings.new(schema)
custom = Gio.Settings.new_with_path(schema + ".custom-keybinding", path)
paths = list(media.get_strv("custom-keybindings"))
remove = "--remove" in sys.argv
key = "" if remove else (root / "hotkey").read_text().strip()
if "\n" in key:
    sys.exit("Use one accelerator in the hotkey file")
for other in paths:
    if other != path and key and Gio.Settings.new_with_path(
            schema + ".custom-keybinding", other).get_string("binding") == key:
        sys.exit(f"{key} already has a custom shortcut. Edit {root / 'hotkey'}.")

def write(settings, name, value):
    setter = settings.set_string if isinstance(value, str) else settings.set_strv
    if not setter(name, value):
        sys.exit(f"Could not update {name}")

mic = "XF86AudioMicMute"
if key == mic and not backup.exists():
    old = {}
    for name in ("mic-mute", "mic-mute-static"):
        if media.props.settings_schema.has_key(name) and mic in media.get_strv(name):
            old[name] = list(media.get_strv(name))
    backup.write_text(json.dumps(old))
if key == mic:
    for name, values in json.loads(backup.read_text()).items():
        if list(media.get_strv(name)) == values:
            write(media, name, [v for v in values if v != mic])
if key:
    write(custom, "name", "Linux Dictation")
    write(custom, "command", shlex.quote(str(Path.home() / ".local/bin/linux-dictation")) + " toggle")
    write(custom, "binding", key)
    if path not in paths:
        write(media, "custom-keybindings", paths + [path])
elif path in paths:
    write(media, "custom-keybindings", [p for p in paths if p != path])
    for field in ("name", "binding", "command"):
        custom.reset(field)
if key != mic and backup.exists():
    for name, values in json.loads(backup.read_text()).items():
        if list(media.get_strv(name)) == [v for v in values if v != mic]:
            write(media, name, values)
    Gio.Settings.sync()
    backup.unlink()
Gio.Settings.sync()
