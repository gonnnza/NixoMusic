use std::time::{Duration, Instant};

use nixomusic_app::playback::Control;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Volume {
    pub percent: u32,
    pub muted: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Backend {
    PipeWire,
    PulseAudio,
}

pub(super) struct SystemVolume {
    next_read: Instant,
    backend: Option<Backend>,
    current: Option<Volume>,
}

impl SystemVolume {
    pub fn new() -> Self {
        Self {
            next_read: Instant::now(),
            backend: None,
            current: None,
        }
    }

    pub fn current(&self) -> Option<Volume> {
        self.current
    }

    pub fn refresh(&mut self) {
        if Instant::now() >= self.next_read {
            self.read();
        }
    }

    /// Devuelve false cuando el comando aún debe manejarlo el reproductor local.
    pub fn control(&mut self, command: &Control) -> bool {
        if !matches!(command, Control::Volume(_) | Control::ToggleMute) || self.backend.is_none() {
            return false;
        }
        // Lee de nuevo antes de modificar por si cambió desde el escritorio.
        self.read();
        if let (Some(backend), Some(volume)) = (self.backend, self.current) {
            backend.control(command, volume);
            self.read();
            return true;
        }
        false
    }

    fn read(&mut self) {
        let found = self
            .backend
            .into_iter()
            .chain(
                [Backend::PipeWire, Backend::PulseAudio]
                    .into_iter()
                    .filter(|candidate| self.backend != Some(*candidate)),
            )
            .find_map(|backend| backend.read().map(|volume| (backend, volume)));
        (self.backend, self.current) = match found {
            Some((backend, volume)) => (Some(backend), Some(volume)),
            None => (None, None),
        };
        let delay = if self.current.is_some() { 500 } else { 5000 };
        self.next_read = Instant::now() + Duration::from_millis(delay);
    }
}

impl Backend {
    fn read(self) -> Option<Volume> {
        match self {
            Self::PipeWire => parse_wpctl(&run("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"])?),
            Self::PulseAudio => parse_pactl(
                &run("pactl", &["get-sink-volume", "@DEFAULT_SINK@"])?,
                &run("pactl", &["get-sink-mute", "@DEFAULT_SINK@"])?,
            ),
        }
    }

    fn control(self, command: &Control, current: Volume) {
        let (program, target) = match self {
            Self::PipeWire => ("wpctl", "@DEFAULT_AUDIO_SINK@"),
            Self::PulseAudio => ("pactl", "@DEFAULT_SINK@"),
        };
        match command {
            Control::ToggleMute => {
                let action = match self {
                    Self::PipeWire => "set-mute",
                    Self::PulseAudio => "set-sink-mute",
                };
                let _ = run(program, &[action, target, "toggle"]);
            }
            Control::Volume(delta) => {
                let mut step = u32::from(delta.unsigned_abs());
                if *delta > 0 {
                    // Respeta los valores por encima de 100% establecidos por el escritorio,
                    // pero la app no aumenta por encima de ese límite.
                    step = step.min(100_u32.saturating_sub(current.percent));
                }
                if step == 0 {
                    return;
                }
                let sign = if *delta > 0 { '+' } else { '-' };
                match self {
                    Self::PipeWire => {
                        let relative = format!("{step}%{sign}");
                        let mut args = vec!["set-volume", target, &relative];
                        if *delta > 0 {
                            args.extend(["--limit", "1.0"]);
                        }
                        let _ = run(program, &args);
                    }
                    Self::PulseAudio => {
                        let relative = format!("{sign}{step}%");
                        let _ = run(program, &["set-sink-volume", target, &relative]);
                    }
                }
            }
            _ => {}
        }
    }
}

fn parse_wpctl(text: &str) -> Option<Volume> {
    let text = text.trim().strip_prefix("Volume:")?;
    let number: f64 = text.split_whitespace().next()?.parse().ok()?;
    if !number.is_finite() || number < 0.0 {
        return None;
    }
    Some(Volume {
        percent: (number * 100.0).round() as u32,
        muted: text.contains("[MUTED]"),
    })
}

fn parse_pactl(volume: &str, mute: &str) -> Option<Volume> {
    let percent = volume
        .split_whitespace()
        .filter_map(|word| word.strip_suffix('%')?.parse().ok())
        .max()?;
    let muted = match mute.trim() {
        "Mute: yes" => true,
        "Mute: no" => false,
        _ => return None,
    };
    Some(Volume { percent, muted })
}

#[cfg(target_os = "linux")]
fn run(program: &str, args: &[&str]) -> Option<String> {
    use std::{
        process::{Command, Stdio},
        thread,
    };

    let mut child = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let until = Instant::now() + Duration::from_millis(250);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => {
                return String::from_utf8(child.wait_with_output().ok()?.stdout).ok();
            }
            Ok(Some(_)) => return None,
            Ok(None) if Instant::now() < until => thread::sleep(Duration::from_millis(5)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn run(_: &str, _: &[&str]) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pipewire_volume_and_mute_without_discarding_the_percentage() {
        assert_eq!(
            parse_wpctl("Volume: 0.52"),
            Some(Volume {
                percent: 52,
                muted: false
            })
        );
        assert_eq!(
            parse_wpctl("Volume: 1.25 [MUTED]\n"),
            Some(Volume {
                percent: 125,
                muted: true
            })
        );
        assert_eq!(parse_wpctl("Volume: NaN"), None);
    }

    #[test]
    fn parses_pulseaudio_channels_and_mute() {
        let channels =
            "Volume: front-left: 32768 / 50% / -18 dB, front-right: 36045 / 55% / -15 dB";
        assert_eq!(
            parse_pactl(channels, "Mute: yes"),
            Some(Volume {
                percent: 55,
                muted: true
            })
        );
        assert_eq!(
            parse_pactl(channels, "Mute: no\n"),
            Some(Volume {
                percent: 55,
                muted: false
            })
        );
        assert_eq!(parse_pactl("No sinks", "Mute: no"), None);
    }
}
