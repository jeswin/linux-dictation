use anyhow::{Context, Result, ensure};
use std::{
    env,
    io::{Cursor, Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
};

use crate::typing::Keyboard;

const RATE: usize = 16000;
const FRAME: usize = RATE / 50; // 20 ms
const MAX_FRAMES: usize = 250;

#[derive(Default)]
struct Phrases {
    samples: Vec<i16>,
    quiet: usize,
    voiced: usize,
}

impl Phrases {
    fn push(&mut self, frame: &[i16]) -> Option<Vec<i16>> {
        let power = frame.iter().map(|&s| i64::from(s).pow(2)).sum::<i64>();
        if power > 180 * 180 * frame.len() as i64 {
            self.quiet = 0;
            self.voiced += 1;
        } else {
            self.quiet += 1;
        }
        self.samples.extend_from_slice(frame);
        let frames = self.samples.len() / FRAME;
        // Prefer pauses, shortening the required gap as a phrase grows.
        let gap = if frames >= 130 { 7 } else { 21 };
        if self.quiet >= gap {
            return self.flush();
        }
        if frames >= MAX_FRAMES {
            // During continuous speech, split at the quietest 80 ms in
            // the last 1.5 s and carry the remaining audio forward.
            let split = (frames - 75..=frames - 4)
                .min_by_key(|&i| {
                    self.samples[i * FRAME..(i + 4) * FRAME]
                        .iter()
                        .map(|&s| i64::from(s).pow(2))
                        .sum::<i64>()
                })
                .unwrap()
                + 2;
            let tail = self.samples.split_off(split * FRAME);
            let phrase = self.flush();
            for chunk in tail.chunks(FRAME) {
                self.push(chunk);
            }
            return phrase;
        }
        None
    }

    fn flush(&mut self) -> Option<Vec<i16>> {
        let phrase = std::mem::take(self);
        (phrase.voiced >= 6).then_some(phrase.samples)
    }
}

fn capture(mut input: impl Read, tx: mpsc::Sender<Vec<i16>>) -> Result<()> {
    let mut phrases = Phrases::default();
    let mut bytes = [0; FRAME * 2];
    let mut used = 0;
    loop {
        let n = input.read(&mut bytes[used..])?;
        used += n;
        if used == bytes.len() || n == 0 {
            let frame: Vec<_> = bytes[..used]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| i16::from_le_bytes(*b))
                .collect();
            if !frame.is_empty()
                && let Some(audio) = phrases.push(&frame)
            {
                tx.send(audio)?;
            }
            used = 0;
        }
        if n == 0 {
            if let Some(audio) = phrases.flush() {
                tx.send(audio)?;
            }
            return Ok(());
        }
    }
}

fn transcribe(audio: Vec<i16>) -> Result<String> {
    let home = PathBuf::from(env::var_os("HOME").context("Missing HOME")?)
        .join(".local/share/linux-dictation");
    let mut wav = Cursor::new(Vec::new());
    let mut writer = hound::WavWriter::new(
        &mut wav,
        hound::WavSpec {
            channels: 1,
            sample_rate: RATE as u32,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )?;
    // Leave space around cut words at a phrase boundary.
    for _ in 0..(RATE / 10) {
        writer.write_sample(0i16)?;
    }
    for sample in audio {
        writer.write_sample(sample)?;
    }
    for _ in 0..(RATE / 3) {
        writer.write_sample(0i16)?;
    }
    writer.finalize()?;
    let mut child = Command::new(home.join("whisper-cli"))
        .arg("-m")
        .arg(home.join("model.bin"))
        .args(["-nt", "-np", "-sns", "-otxt", "-f", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("Cannot start whisper-cli")?;
    let sent = child.stdin.take().unwrap().write_all(wav.get_ref());
    let out = child.wait_with_output()?;
    ensure!(
        out.status.success(),
        "Whisper failed. Check the installed model."
    );
    sent?;
    let text = String::from_utf8(out.stdout)?;
    // Never send Return or Tab to the focused application.
    Ok(text.split_whitespace().collect::<Vec<_>>().join(" "))
}

pub fn stream(input: impl Read + Send + 'static, cancel: &AtomicBool) -> Result<bool> {
    // Keep draining PipeWire while the previous phrase is being decoded.
    let (tx, rx) = mpsc::channel();
    let reader = thread::spawn(move || capture(input, tx));
    let mut keyboard = Keyboard::default();
    let mut typed = false;
    for audio in rx {
        if cancel.load(Ordering::Acquire) {
            break;
        }
        let text = transcribe(audio)?;
        if text.is_empty() || cancel.load(Ordering::Acquire) {
            continue;
        }
        let phrase = if typed { format!(" {text}") } else { text };
        keyboard.type_text(&phrase, cancel)?;
        typed = true;
    }
    reader
        .join()
        .map_err(|_| anyhow::anyhow!("Audio reader failed"))??;
    Ok(typed)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn silence_and_clicks_are_ignored() {
        let mut p = Phrases::default();
        p.push(&[1200; FRAME]);
        for _ in 0..300 {
            assert!(p.push(&[0; FRAME]).is_none());
        }
        assert!(p.flush().is_none());
    }
    #[test]
    fn pause_emits_once_and_stop_flushes_tail() {
        let mut p = Phrases::default();
        for _ in 0..50 {
            assert!(p.push(&[900; FRAME]).is_none());
        }
        for _ in 0..20 {
            assert!(p.push(&[0; FRAME]).is_none());
        }
        assert_eq!(p.push(&[0; FRAME]).unwrap().len(), 71 * FRAME);
        assert!(p.flush().is_none());
        for _ in 0..13 {
            p.push(&[800; FRAME]);
        }
        assert_eq!(p.flush().unwrap().len(), 13 * FRAME);
    }
    #[test]
    fn uninterrupted_speech_has_bounded_latency() {
        let mut p = Phrases::default();
        for _ in 1..MAX_FRAMES {
            assert!(p.push(&[900; FRAME]).is_none());
        }
        assert!(p.push(&[900; FRAME]).is_some());
    }
}
