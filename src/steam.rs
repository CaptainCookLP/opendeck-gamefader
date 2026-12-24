//! Steam-Dateien lesen: Installationsordner, Bibliotheken, appmanifest, gameprocess_log.
//! Alles hier ist plattformunabhaengig und per Unit-Test abgedeckt.

use regex::Regex;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Ein Ereignis aus `logs/gameprocess_log.txt`.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum LogEvent {
    Added { app_id: u32, pid: u32 },
    Removed { app_id: u32, pid: u32 },
}

/// Parst eine Logzeile. Toleriert mehrere Formulierungen, z. B.
/// `AppID 730 adding PID 1234 as a tracked process "..."` und
/// `AppID 730 no longer tracking PID 1234, exit code 0`.
pub fn parse_log_line(line: &str) -> Option<LogEvent> {
    let re = Regex::new(r"(?i)AppID\s+(\d+).*?PID\s+(\d+)").ok()?;
    let c = re.captures(line)?;
    let app_id: u32 = c[1].parse().ok()?;
    let pid: u32 = c[2].parse().ok()?;
    let l = line.to_ascii_lowercase();
    // Nur die Formulierungen von Steam; Pfade in der Zeile duerfen nichts ausloesen.
    let head = &l[..l.find("pid").unwrap_or(l.len())];
    let tail = &l[l.find("pid").unwrap_or(0)..];
    if tail.contains("no longer tracking") || head.contains("no longer tracking") {
        Some(LogEvent::Removed { app_id, pid })
    } else if tail.contains("as a tracked process") || head.contains("adding") {
        Some(LogEvent::Added { app_id, pid })
    } else {
        None
    }
}

/// Standard-Steam-Ordner (ohne Registry).
pub fn default_steam_dirs() -> Vec<PathBuf> {
    let mut v = vec![
        PathBuf::from(r"C:\Program Files (x86)\Steam"),
        PathBuf::from(r"C:\Program Files\Steam"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        let h = PathBuf::from(home);
        v.push(h.join(".steam/steam"));
        v.push(h.join(".local/share/Steam"));
        v.push(h.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"));
    }
    v
}

/// Gueltig, wenn der Ordner `steamapps` oder `logs` enthaelt.
pub fn is_steam_dir(p: &Path) -> bool {
    p.join("steamapps").is_dir() || p.join("logs").is_dir()
}

/// Liest alle Bibliotheksordner (`steamapps`-Eltern) aus libraryfolders.vdf.
pub fn library_folders(steam_dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![steam_dir.to_path_buf()];
    let f = steam_dir.join("steamapps").join("libraryfolders.vdf");
    if let Ok(txt) = std::fs::read_to_string(f) {
        let re = Regex::new(r#""path"\s+"([^"]+)""#).unwrap();
        for c in re.captures_iter(&txt) {
            let p = PathBuf::from(c[1].replace(r"\\", r"\"));
            if !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out
}

/// Liest `RunningAppID` aus `registry.vdf` (Linux); 0 wenn nichts laeuft.
#[cfg_attr(windows, allow(dead_code))]
pub fn running_app_id(registry_vdf: &str) -> u32 {
    vdf_value(registry_vdf, "RunningAppID")
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppInfo {
    pub name: String,
    pub install_dir: PathBuf,
}

fn vdf_value(txt: &str, key: &str) -> Option<String> {
    let re = Regex::new(&format!(r#"(?i)"{}"\s+"([^"]*)""#, regex::escape(key))).ok()?;
    re.captures(txt).map(|c| c[1].replace(r"\\", r"\"))
}

/// Liest `appmanifest_<id>.acf` in allen Bibliotheken.
pub fn app_info(steam_dir: &Path, app_id: u32) -> Option<AppInfo> {
    for lib in library_folders(steam_dir) {
        let apps = lib.join("steamapps");
        let acf = apps.join(format!("appmanifest_{app_id}.acf"));
        if let Ok(txt) = std::fs::read_to_string(&acf) {
            let name = vdf_value(&txt, "name")?;
            let dir = vdf_value(&txt, "installdir")?;
            return Some(AppInfo {
                name,
                install_dir: apps.join("common").join(dir),
            });
        }
    }
    None
}

/// Zustand, der aus dem Log aufgebaut wird: PID -> AppID, Reihenfolge der Starts.
#[derive(Default, Debug)]
pub struct LogState {
    pub pids: HashMap<u32, u32>,
    pub order: Vec<u32>, // PIDs in Startreihenfolge
}

impl LogState {
    pub fn apply(&mut self, e: LogEvent) {
        match e {
            LogEvent::Added { app_id, pid } => {
                self.pids.insert(pid, app_id);
                self.order.retain(|p| *p != pid);
                self.order.push(pid);
            }
            LogEvent::Removed { pid, .. } => {
                self.pids.remove(&pid);
                self.order.retain(|p| *p != pid);
            }
        }
    }
}

/// Liest ab `pos` neue Zeilen. Wird die Datei kleiner, startet sie bei 0 (Rueckgabe `reset`).
pub fn read_log_since(path: &Path, pos: u64) -> (Vec<LogEvent>, u64, bool) {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(path) else {
        return (vec![], 0, pos != 0);
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let (start, reset) = if len < pos { (0, true) } else { (pos, false) };
    if f.seek(SeekFrom::Start(start)).is_err() {
        return (vec![], pos, false);
    }
    let mut buf = Vec::new();
    let _ = f.read_to_end(&mut buf);
    // nur komplette Zeilen verarbeiten
    let end = buf
        .iter()
        .rposition(|b| *b == b'\n')
        .map(|i| i + 1)
        .unwrap_or(0);
    let txt = String::from_utf8_lossy(&buf[..end]);
    let ev = txt.lines().filter_map(parse_log_line).collect();
    (ev, start + end as u64, reset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_log_lines() {
        let a = r#"[2026-12-20 13:57:45] AppID 5472080 adding PID 31312 as a tracked process "C:\g\game.exe -x""#;
        let r = "[2026-12-20 14:29:51] AppID 5472080 no longer tracking PID 31312, exit code 0";
        assert_eq!(
            parse_log_line(a),
            Some(LogEvent::Added {
                app_id: 5472080,
                pid: 31312
            })
        );
        assert_eq!(
            parse_log_line(r),
            Some(LogEvent::Removed {
                app_id: 5472080,
                pid: 31312
            })
        );
        assert_eq!(parse_log_line("irgendwas anderes"), None);
    }

    #[test]
    fn paths_do_not_confuse_the_parser() {
        let l = r#"[2026-01-01 10:00:00] AppID 9 adding PID 77 as a tracked process ""C:\Games\Removed Exited\a.exe""#;
        assert_eq!(
            parse_log_line(l),
            Some(LogEvent::Added { app_id: 9, pid: 77 })
        );
    }

    #[test]
    fn replays_real_log() {
        let log = include_str!("../tests/fixtures/gameprocess_log.txt");
        let mut s = LogState::default();
        let mut after_start = None;
        for line in log.lines() {
            if let Some(e) = parse_log_line(line) {
                s.apply(e);
            }
            if line.contains("20:21:03") && line.contains("UnityCrashHandler64") {
                after_start = Some((s.pids.clone(), s.order.clone()));
            }
        }
        // Mitten im Spiel: Spiel + CrashHandler laufen, beide gehoeren zu AppID 3314790
        let (pids, order) = after_start.unwrap();
        assert_eq!(pids.len(), 2);
        assert!(pids.values().all(|a| *a == 3314790));
        assert_eq!(order, vec![29400, 25276]);
        // Am Ende sind alle Prozesse wieder entfernt
        assert!(s.pids.is_empty());
    }

    #[test]
    fn reads_running_app_from_registry_vdf() {
        let t = "\"Registry\"\n{\n\t\"HKCU\"\n\t{\n\t\t\"Software\"\n\t\t{\n\t\t\t\"Valve\"\n\t\t\t{\n\t\t\t\t\"Steam\"\n\t\t\t\t{\n\t\t\t\t\t\"RunningAppID\"\t\t\"3314790\"\n\t\t\t\t}\n\t\t\t}\n\t\t}\n\t}\n}";
        assert_eq!(running_app_id(t), 3314790);
        assert_eq!(running_app_id("\"RunningAppID\"\t\"0\""), 0);
        assert_eq!(running_app_id(""), 0);
    }

    #[test]
    fn state_tracks_order() {
        let mut s = LogState::default();
        s.apply(LogEvent::Added { app_id: 1, pid: 10 });
        s.apply(LogEvent::Added { app_id: 2, pid: 20 });
        s.apply(LogEvent::Removed { app_id: 2, pid: 20 });
        assert_eq!(s.order, vec![10]);
    }

    #[test]
    fn reads_acf_and_libraries() {
        let d = std::env::temp_dir().join(format!("sv_test_{}", std::process::id()));
        let apps = d.join("steamapps");
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(
            apps.join("libraryfolders.vdf"),
            format!(
                "\"libraryfolders\"\n{{\n\"0\"\n{{\n\"path\"\t\t\"{}\"\n}}\n}}",
                d.to_string_lossy().replace('\\', r"\\")
            ),
        )
        .unwrap();
        std::fs::write(apps.join("appmanifest_7.acf"),
            "\"AppState\"\n{\n\"appid\"\t\"7\"\n\"name\"\t\"Test Game\"\n\"installdir\"\t\"TestGame\"\n}").unwrap();
        let i = app_info(&d, 7).unwrap();
        assert_eq!(i.name, "Test Game");
        assert!(i.install_dir.ends_with("TestGame"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn log_incremental_and_reset() {
        let f = std::env::temp_dir().join(format!("sv_log_{}.txt", std::process::id()));
        std::fs::write(
            &f,
            "AppID 1 adding PID 5 as a tracked process\nAppID 1 no longer",
        )
        .unwrap();
        let (ev, pos, _) = read_log_since(&f, 0);
        assert_eq!(ev.len(), 1);
        std::fs::write(&f, "AppID 2 adding PID 6 as a tracked process\n").unwrap();
        let (ev2, _, reset) = read_log_since(&f, pos + 100);
        assert!(reset);
        assert_eq!(ev2, vec![LogEvent::Added { app_id: 2, pid: 6 }]);
        let _ = std::fs::remove_file(&f);
    }
}
