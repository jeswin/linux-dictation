use anyhow::{Context, Result, ensure};
use std::{
    env,
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
};
use zbus::{
    blocking::{Connection, Proxy},
    zvariant::OwnedObjectPath,
};

const MUTTER: &str = "org.gnome.Mutter.RemoteDesktop";

#[derive(Default)]
pub struct Keyboard {
    session: Option<Proxy<'static>>,
}

fn start_session() -> Result<Proxy<'static>> {
    let conn = Connection::session()?;
    let path: OwnedObjectPath =
        Proxy::new(&conn, MUTTER, "/org/gnome/Mutter/RemoteDesktop", MUTTER)?
            .call("CreateSession", &())?;
    let session = Proxy::new_owned(conn, MUTTER, path, "org.gnome.Mutter.RemoteDesktop.Session")?;
    session.call::<_, _, ()>("Start", &())?;
    Ok(session)
}

impl Keyboard {
    pub fn type_text(&mut self, text: &str, cancel: &AtomicBool) -> Result<()> {
        let desktop = env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        if env::var_os("WAYLAND_DISPLAY").is_none() {
            let status = Command::new("xdotool")
                .args(["type", "--delay", "2", "--", text])
                .status()
                .context("Cannot start xdotool")?;
            ensure!(status.success(), "xdotool could not type text");
        } else if desktop.split(':').any(|s| s == "GNOME") {
            if self.session.is_none() {
                self.session =
                    Some(start_session().context("GNOME could not start keyboard input")?);
            }
            let session = self.session.as_ref().unwrap();
            for c in text.chars().filter(|c| !c.is_control()) {
                if cancel.load(Ordering::Acquire) {
                    break;
                }
                // Latin-1 keysyms match their code points. Normalize common
                // punctuation for layouts without dedicated typographic keys.
                let sym = match c {
                    '‘' | '’' => '\'' as u32,
                    '“' | '”' => '"' as u32,
                    '–' | '—' => '-' as u32,
                    _ if c as u32 <= 255 => c as u32,
                    _ => 0x01000000 | c as u32,
                };
                for down in [true, false] {
                    session
                        .call::<_, _, ()>("NotifyKeyboardKeysym", &(sym, down))
                        .context("GNOME keyboard input failed")?;
                }
            }
        } else {
            let status = Command::new("wtype")
                .args(["--", text])
                .status()
                .context("Cannot start wtype")?;
            ensure!(status.success(), "This compositor does not support wtype");
        }
        Ok(())
    }
}
impl Drop for Keyboard {
    fn drop(&mut self) {
        if let Some(session) = self.session.take() {
            let _ = session.call::<_, _, ()>("Stop", &());
        }
    }
}
