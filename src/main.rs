mod microphone;
mod speech;
mod typing;
use anyhow::{Context, Result, ensure};
use ksni::blocking::TrayMethods;
use std::{
    env, fs,
    os::unix::{net::UnixDatagram, process::CommandExt},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Sender},
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq)]
enum State {
    Idle,
    Recording,
    Busy,
}
enum Action {
    Toggle,
    Cancel,
    Quit,
    Done(Result<bool>),
}
struct Tray {
    state: State,
    tx: Sender<Action>,
}
impl ksni::Tray for Tray {
    fn id(&self) -> String {
        "linux-dictation".into()
    }
    fn title(&self) -> String {
        "Linux Dictation".into()
    }
    fn icon_name(&self) -> String {
        match self.state {
            State::Idle => "audio-input-microphone",
            State::Recording => "", // Use the red pixmap even with monochrome icon themes.
            State::Busy => "system-run",
        }
        .into()
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        if self.state != State::Recording {
            return Vec::new();
        }
        // A red record dot with a smooth edge, in StatusNotifierItem ARGB format.
        let size = 32;
        let mut data = Vec::with_capacity(size * size * 4);
        for y in 0..size {
            for x in 0..size {
                let radius = (x as f32 - 15.5).hypot(y as f32 - 15.5);
                let alpha = ((13.5 - radius).clamp(0.0, 1.0) * 255.0) as u8;
                data.extend_from_slice(&[alpha, 255, 52, 63]);
            }
        }
        vec![ksni::Icon {
            width: size as i32,
            height: size as i32,
            data,
        }]
    }
    fn activate(&mut self, _: i32, _: i32) {
        let _ = self.tx.send(Action::Toggle);
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::StandardItem;
        vec![
            StandardItem {
                label: match self.state {
                    State::Idle => "Start dictation",
                    State::Recording => "Finish dictation",
                    State::Busy => "Transcribing…",
                }
                .into(),
                enabled: self.state != State::Busy,
                activate: Box::new(|t: &mut Self| {
                    let _ = t.tx.send(Action::Toggle);
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Cancel pending text".into(),
                enabled: self.state != State::Idle,
                activate: Box::new(|t: &mut Self| {
                    let _ = t.tx.send(Action::Cancel);
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Quit".into(),
                activate: Box::new(|t: &mut Self| {
                    let _ = t.tx.send(Action::Quit);
                }),
                ..Default::default()
            }
            .into(),
        ]
    }
}
struct Recording {
    child: Child,
    cancel: Arc<AtomicBool>,
    started: Instant,
}
impl Recording {
    fn start(tx: Sender<Action>) -> Result<Self> {
        let path = PathBuf::from(env::var_os("HOME").context("Missing HOME")?)
            .join(".config/linux-dictation/microphone");
        let config = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e).with_context(|| format!("Cannot read {}", path.display())),
        };
        let target = config.trim();
        let mut cmd = Command::new("pw-record");
        if !matches!(target, "" | "default") {
            ensure!(
                !target.contains(['\n', '\r']) && target.parse::<u64>().is_err(),
                "Use one PipeWire source name in {}",
                path.display()
            );
            let target = microphone::resolve(target)?;
            // Do not silently capture another device when the selected mic is absent.
            cmd.arg(format!("--target={target}"))
                .arg("--properties={ node.dont-fallback = true node.dont-reconnect = true }");
            eprintln!("Microphone target: {target}");
        } else {
            eprintln!("Microphone target: system default");
        }
        cmd.args(["--rate=16000", "--channels=1", "--format=s16", "--raw", "-"])
            .stdout(Stdio::piped());
        // Stop capturing even if the tray process crashes.
        let parent = std::process::id();
        unsafe {
            cmd.pre_exec(move || {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) < 0
                    || libc::getppid() as u32 != parent
                {
                    return Err(std::io::Error::other("Recorder lost parent"));
                }
                Ok(())
            });
        }

        let mut child = cmd.spawn().context("Cannot start pw-record")?;
        let input = child.stdout.take().unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        thread::spawn(move || {
            let _ = tx.send(Action::Done(speech::stream(input, &flag)));
        });
        Ok(Self {
            child,
            cancel,
            started: Instant::now(),
        })
    }
    fn stop(&mut self, cancel: bool) {
        if cancel {
            self.cancel.store(true, Ordering::Release);
        }
        // Closing the pipe flushes the last partial phrase to the decoder.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Drop for Recording {
    fn drop(&mut self) {
        self.stop(true);
    }
}
fn main() -> Result<()> {
    let runtime =
        PathBuf::from(env::var_os("XDG_RUNTIME_DIR").context("Run in a desktop session")?);
    let socket = runtime.join("linux-dictation.sock");
    if let Some(arg) = env::args().nth(1) {
        ensure!(
            matches!(arg.as_str(), "toggle" | "cancel" | "quit"),
            "Usage: linux-dictation [toggle|cancel|quit]"
        );
        UnixDatagram::unbound()?
            .send_to(arg.as_bytes(), socket)
            .context("Start linux-dictation first")?;
        return Ok(());
    }
    let lock = fs::File::create(runtime.join("linux-dictation.lock"))?;
    lock.try_lock().context("Already running")?;
    let _ = fs::remove_file(&socket);
    let listener = UnixDatagram::bind(&socket)?;
    let (tx, rx) = mpsc::channel();
    let sender = tx.clone();
    thread::spawn(move || {
        let mut buf = [0; 16];
        while let Ok(n) = listener.recv(&mut buf) {
            let action = match &buf[..n] {
                b"toggle" => Action::Toggle,
                b"cancel" => Action::Cancel,
                b"quit" => Action::Quit,
                _ => continue,
            };
            if sender.send(action).is_err() {
                break;
            }
        }
    });
    let tray = Tray {
        state: State::Idle,
        tx: tx.clone(),
    }
    .assume_sni_available(true)
    .spawn()?;

    let mut recording: Option<Recording> = None;
    let mut state = State::Idle;
    loop {
        let action = match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(a) => a,
            Err(_) => {
                if state == State::Recording
                    && recording
                        .as_ref()
                        .is_some_and(|r| r.started.elapsed() >= Duration::from_secs(300))
                {
                    Action::Toggle
                } else {
                    continue;
                }
            }
        };
        match action {
            Action::Quit => break,
            Action::Done(result) => {
                let Some(r) = recording.take() else { continue };
                if !r.cancel.load(Ordering::Acquire) {
                    match result {
                        Err(e) => eprintln!("{e:#}"),
                        Ok(_) if state == State::Recording => eprintln!(
                            "Recorder stopped. Check the microphone setting and PipeWire input.",
                        ),
                        Ok(false) => eprintln!("No speech detected"),
                        Ok(true) => eprintln!("Dictation finished"),
                    }
                }
                state = State::Idle;
            }
            Action::Toggle if state == State::Idle => match Recording::start(tx.clone()) {
                Ok(r) => {
                    recording = Some(r);
                    state = State::Recording;
                    eprintln!("Recording started");
                }
                Err(e) => eprintln!("{e:#}"),
            },
            Action::Toggle if state == State::Busy => continue,
            Action::Toggle | Action::Cancel => {
                if let Some(r) = recording.as_mut() {
                    r.stop(matches!(action, Action::Cancel));
                    state = State::Busy;
                }
            }
        }
        tray.update(|t| t.state = state);
    }
    let _ = fs::remove_file(socket);
    Ok(())
}
