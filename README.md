# Linux Dictation

Focus a text field and press your shortcut. Speak naturally, pausing between
phrases. The app runs Whisper locally and types English text as phrases arrive.
Press again to finish. **Keep the field focused until the tray returns to idle.**
Switching apps can send pending text to the new window. No clipboard or
manual paste is involved.

The tray shows a microphone when idle, a **red dot** while recording, and
a gear while finishing transcription. Linux Dictation sends no desktop
notifications. GNOME may still show its own microphone and input indicators.

The recorder splits on pauses or after about five seconds of continuous speech.
Inference adds a delay that depends on your CPU. Words near a cut may be
misheard. Recording ends automatically after five minutes. The tray's
**Cancel pending text** stops the recording and drops queued speech.
Text already typed stays in the document.

## Install or update

Designed for Ubuntu GNOME with PipeWire, AppIndicator support and a recent
stable Rust toolchain. Run as your desktop user.

```sh
git clone https://github.com/jeswin/linux-dictation.git
cd linux-dictation
./install.sh
```

On first install the script detects Keychron K8 keyboards (including the
K8 Pro) and binds Super+C. Use `./install.sh --keychron` to force this choice
if the keyboard was disconnected. Other keyboards default to
`XF86AudioMicMute`, which takes over the microphone mute key on GNOME.
Changing away from this shortcut restores the original mute binding if
unchanged. Running `./install.sh` again keeps your saved settings.

The installer finds Cargo on PATH or in `~/.cargo/bin`, installs missing apt
dependencies with sudo, builds the app and whisper.cpp, and downloads the
English base.en model (~142 MiB). It reuses the installed engine and model
on updates. Audio is processed in memory. No speech service or API key is
required.

## Start and quit

Open **Linux Dictation** from Activities or run this from the repo

```sh
./run.sh
```

Run `./quit.sh` to stop the tray and discard pending dictation. From any
directory you can also use `~/.local/bin/linux-dictation quit`. Quitting
leaves login autostart enabled.

The shortcut toggles recording when the app is
running. To test independently of the keyboard, use the tray menu or run
`~/.local/bin/linux-dictation toggle`. To cancel, run
`~/.local/bin/linux-dictation cancel`.

## Choose a microphone

The installer saves the PipeWire source name in
`~/.config/linux-dictation/microphone` beside the hotkey setting.
When exactly one Realtek Audio USB input is present, the installer selects
it for dictation. Otherwise it writes `default` to follow the system input.
Other applications keep their existing audio settings.

Run `wpctl status -n` and copy a source name from **Sources** into the file.
Use the full name (such as `alsa_input.usb-…`) without the numeric ID or
volume. The app reads the file at the start of each recording. If its audio profile
changes, the app follows the same ALSA device when it has a single available
input. If it is disconnected or the choice is ambiguous, select another
source or write `default` to use the system input again.

## Change the shortcut

Edit `~/.config/linux-dictation/hotkey` and apply it from the repo. For example,

```sh
echo '<Control><Alt>d' > ~/.config/linux-dictation/hotkey
./install.sh --apply
```

An empty file disables the shortcut. If Super+C works but the mic key
still types a letter, use GNOME's custom shortcut capture dialog to identify
the combination. Do not bind plain C since it would intercept normal typing.

## Desktop support

GNOME Wayland uses Mutter's local virtual keyboard through its RemoteDesktop
D-Bus interface. GNOME may show a remote control indicator during typing.
The app requests no screen capture and opens no network listener. It sends
printable keystrokes using your keyboard layout. Some special characters
may require a different layout. Avoid holding modifier keys during typing.

Outside GNOME, bind the absolute path to `~/.local/bin/linux-dictation toggle`
in your desktop's global shortcut settings. X11 uses xdotool. Other Wayland
compositors need wtype and support for the virtual keyboard protocol.
On non-apt systems install a C++ compiler, make, CMake, curl, pw-record,
pw-dump, and the applicable typing tool first. GNOME shortcut setup uses
Python 3 and PyGObject. The tray requires a StatusNotifierItem host.

## Troubleshooting and removal

Check your selected PipeWire input and `~/.local/share/linux-dictation/tray.log`
for the instance started by the installer. Run `./install.sh --uninstall` to
remove the app, login entry, launcher, GNOME shortcut, engine and model.
This keeps preferences and system packages.

## Tests

Run `cargo test --locked` and then
`cargo build --locked && dbus-run-session -- bash tests/smoke.sh`.
The smoke test uses isolated settings and simulated audio, transcription,
and keyboard output. It checks cancellation, live typing, and final flushing.
