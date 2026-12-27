use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::process::Command;

/// Prefer the saved node. Only follow profile changes on the same ALSA
/// input when the device has exactly one available capture source.
fn select<'a>(saved: &str, sources: impl Iterator<Item = &'a str>) -> Result<&'a str> {
    let device = saved
        .rsplit_once('.')
        .map(|(base, _)| base)
        .filter(|base| base.starts_with("alsa_input."));
    let mut alternative = None;
    let mut ambiguous = false;
    for name in sources {
        if name == saved {
            return Ok(name);
        }
        if let Some(base) = device
            && name
                .rsplit_once('.')
                .is_some_and(|(other, _)| other == base)
        {
            ambiguous |= alternative.replace(name).is_some();
        }
    }
    ensure!(
        !ambiguous,
        "Multiple inputs on this device. Choose one in ~/.config/linux-dictation/microphone"
    );
    alternative.context("Selected microphone unavailable. Reconnect it or check ~/.config/linux-dictation/microphone")
}

pub fn resolve(saved: &str) -> Result<String> {
    let output = Command::new("pw-dump")
        .output()
        .context("Cannot list PipeWire inputs")?;
    ensure!(
        output.status.success(),
        "Cannot connect to PipeWire to list microphones"
    );
    let nodes: Vec<Value> =
        serde_json::from_slice(&output.stdout).context("Invalid pw-dump output")?;
    let sources = nodes
        .iter()
        .filter(|n| n["type"] == "PipeWire:Interface:Node")
        .map(|n| &n["info"]["props"])
        .filter(|props| props["media.class"] == "Audio/Source")
        .filter_map(|props| props["node.name"].as_str());
    Ok(select(saved, sources)?.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    const DIGITAL: &str = "alsa_input.usb-Realtek-00.iec958-stereo";
    const ANALOG: &str = "alsa_input.usb-Realtek-00.analog-stereo";
    const OTHER: &str = "alsa_input.usb-Realtek-001.analog-stereo";

    #[test]
    fn follows_profile_change_and_prefers_exact_match() {
        assert_eq!(
            select(DIGITAL, [OTHER, ANALOG].into_iter()).unwrap(),
            ANALOG
        );
        assert_eq!(
            select(DIGITAL, [ANALOG, DIGITAL].into_iter()).unwrap(),
            DIGITAL
        );
    }
    #[test]
    fn refuses_unrelated_or_ambiguous_devices() {
        assert!(select(DIGITAL, [OTHER].into_iter()).is_err());
        assert!(
            select(
                DIGITAL,
                [ANALOG, "alsa_input.usb-Realtek-00.mono"].into_iter()
            )
            .is_err()
        );
    }
}
