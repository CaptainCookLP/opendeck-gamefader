//! Lautstaerke pro Prozess.
//! Windows: Audiositzungen (Core Audio). Linux: Sink-Inputs von PulseAudio/PipeWire ueber `pactl`.
//! Auf anderen Plattformen gibt es nur einen Platzhalter, damit der Rest testbar bleibt.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vol {
    pub level: f32, // 0.0 ..= 1.0
    pub muted: bool,
}

#[cfg(windows)]
mod imp {
    use super::Vol;
    use windows::core::Interface;
    use windows::Win32::Foundation::BOOL;
    use windows::Win32::Media::Audio::*;
    use windows::Win32::System::Com::*;

    fn for_each_session(
        pids: &[u32],
        mut f: impl FnMut(&ISimpleAudioVolume),
    ) -> windows::core::Result<usize> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let dev = en.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
            let mgr: IAudioSessionManager2 = dev.Activate(CLSCTX_ALL, None)?;
            let list = mgr.GetSessionEnumerator()?;
            let mut n = 0;
            for i in 0..list.GetCount()? {
                let ctl = list.GetSession(i)?;
                let c2: IAudioSessionControl2 = ctl.cast()?;
                let pid = c2.GetProcessId().unwrap_or(0);
                if pid != 0 && pids.contains(&pid) {
                    if let Ok(v) = ctl.cast::<ISimpleAudioVolume>() {
                        f(&v);
                        n += 1;
                    }
                }
            }
            Ok(n)
        }
    }

    pub fn get(pids: &[u32]) -> Option<Vol> {
        let mut best: Option<Vol> = None;
        let _ = for_each_session(pids, |v| unsafe {
            let level = v.GetMasterVolume().unwrap_or(1.0);
            let muted = v.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            best = Some(match best {
                Some(b) => Vol {
                    level: b.level.max(level),
                    muted: b.muted && muted,
                },
                None => Vol { level, muted },
            });
        });
        best
    }

    /// Setzt Lautstaerke und/oder Stumm auf allen Sitzungen der PIDs. `true` wenn mind. eine Sitzung gefunden.
    pub fn set(pids: &[u32], level: Option<f32>, muted: Option<bool>) -> bool {
        for_each_session(pids, |v| unsafe {
            if let Some(l) = level {
                let _ = v.SetMasterVolume(l.clamp(0.0, 1.0), std::ptr::null());
            }
            if let Some(m) = muted {
                let _ = v.SetMute(BOOL::from(m), std::ptr::null());
            }
        })
        .map(|n| n > 0)
        .unwrap_or(false)
    }
}

/// Ein Wiedergabestrom (Sink-Input) aus `pactl list sink-inputs`.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub struct SinkInput {
    pub index: u32,
    pub pid: u32,
    pub level: f32,
    pub muted: bool,
}

/// Parst die Textausgabe von `LC_ALL=C pactl list sink-inputs` (PulseAudio und PipeWire).
/// Die Lautstaerke ist der Hoechstwert der Kanaele in Prozent.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn parse_sink_inputs(txt: &str) -> Vec<SinkInput> {
    let mut out = Vec::new();
    let mut cur: Option<SinkInput> = None;
    for line in txt.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("Sink Input #") {
            out.extend(cur.take().filter(|s| s.pid != 0));
            cur = rest.trim().parse().ok().map(|index| SinkInput {
                index,
                pid: 0,
                level: 1.0,
                muted: false,
            });
            continue;
        }
        let Some(s) = cur.as_mut() else { continue };
        if let Some(v) = t.strip_prefix("Mute:") {
            s.muted = v.trim() == "yes";
        } else if let Some(v) = t.strip_prefix("Volume:") {
            // "front-left: 65536 / 100% / 0.00 dB,   front-right: ..."
            let max = v
                .split('/')
                .filter_map(|p| p.trim().strip_suffix('%'))
                .filter_map(|p| p.trim().parse::<f32>().ok())
                .fold(None, |m: Option<f32>, x| Some(m.map_or(x, |m| m.max(x))));
            if let Some(p) = max {
                s.level = p / 100.0;
            }
        } else if let Some(v) = t.strip_prefix("application.process.id = ") {
            s.pid = v.trim().trim_matches('"').parse().unwrap_or(0);
        }
    }
    out.extend(cur.filter(|s| s.pid != 0));
    out
}

#[cfg(target_os = "linux")]
mod imp {
    use super::{parse_sink_inputs, SinkInput, Vol};
    use std::process::{Command, Stdio};

    fn pactl(args: &[&str]) -> Option<String> {
        let out = Command::new("pactl")
            .args(args)
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    }

    fn sessions(pids: &[u32]) -> Vec<SinkInput> {
        pactl(&["list", "sink-inputs"])
            .map(|t| parse_sink_inputs(&t))
            .unwrap_or_default()
            .into_iter()
            .filter(|s| pids.contains(&s.pid))
            .collect()
    }

    pub fn get(pids: &[u32]) -> Option<Vol> {
        sessions(pids).into_iter().fold(None, |best, s| {
            Some(match best {
                Some(b) => Vol {
                    level: b.level.max(s.level),
                    muted: b.muted && s.muted,
                },
                None => Vol {
                    level: s.level,
                    muted: s.muted,
                },
            })
        })
    }

    pub fn set(pids: &[u32], level: Option<f32>, muted: Option<bool>) -> bool {
        let list = sessions(pids);
        for s in &list {
            let idx = s.index.to_string();
            if let Some(l) = level {
                let pct = format!("{}%", (l.clamp(0.0, 1.0) * 100.0).round() as u32);
                let _ = pactl(&["set-sink-input-volume", &idx, &pct]);
            }
            if let Some(m) = muted {
                let _ = pactl(&["set-sink-input-mute", &idx, if m { "1" } else { "0" }]);
            }
        }
        !list.is_empty()
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use super::Vol;
    pub fn get(_pids: &[u32]) -> Option<Vol> {
        None
    }
    pub fn set(_pids: &[u32], _level: Option<f32>, _muted: Option<bool>) -> bool {
        false
    }
}

pub use imp::{get, set};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pactl_sink_inputs() {
        let txt = r#"Sink Input #42
	Driver: PipeWire
	Owner Module: n/a
	Client: 41
	Sink: 50
	Sample Specification: float32le 2ch 48000Hz
	Mute: no
	Volume: front-left: 42598 /  65% / -11.23 dB,   front-right: 45875 /  70% / -9.30 dB
	        balance 0.07
	Properties:
		application.name = "Game"
		application.process.id = "1234"
		media.name = "audio stream"

Sink Input #43
	Mute: yes
	Volume: mono: 65536 / 100% / 0.00 dB
	Properties:
		application.process.id = "99"
Sink Input #44
	Mute: no
	Volume: mono: 65536 / 100% / 0.00 dB
	Properties:
		application.name = "ohne PID"
"#;
        let v = parse_sink_inputs(txt);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].index, 42);
        assert_eq!(v[0].pid, 1234);
        assert!(!v[0].muted);
        assert!((v[0].level - 0.70).abs() < 1e-6);
        assert_eq!(v[1].index, 43);
        assert_eq!(v[1].pid, 99);
        assert!(v[1].muted);
        assert!((v[1].level - 1.0).abs() < 1e-6);
    }
}
