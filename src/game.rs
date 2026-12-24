//! Erkennung des laufenden Steam-Spiels: erst gameprocess_log, dann Registry.

use crate::steam::{self, LogState};
use std::collections::HashSet;
use std::path::PathBuf;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Log,
    Registry,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Game {
    pub app_id: u32,
    pub name: String,
    pub pids: Vec<u32>,
    pub source: Source,
}

pub struct Detector {
    pub steam_dir: Option<PathBuf>,
    log_pos: u64,
    state: LogState,
    sys: System,
}

#[cfg(windows)]
fn registry_steam_path() -> Option<PathBuf> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let k = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Valve\Steam")
        .ok()?;
    let p: String = k.get_value("SteamPath").ok()?;
    Some(PathBuf::from(p.replace('/', "\\")))
}
#[cfg(not(windows))]
fn registry_steam_path() -> Option<PathBuf> {
    None
}

#[cfg(windows)]
fn registry_running_app() -> u32 {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Valve\Steam")
        .and_then(|k| k.get_value::<u32, _>("RunningAppID"))
        .unwrap_or(0)
}
/// Linux: Steam schreibt seine "Registry" nach `~/.steam/registry.vdf`.
#[cfg(not(windows))]
fn registry_running_app() -> u32 {
    let Some(home) = std::env::var_os("HOME") else {
        return 0;
    };
    let h = PathBuf::from(home);
    [
        h.join(".steam/registry.vdf"),
        h.join(".var/app/com.valvesoftware.Steam/.steam/registry.vdf"),
    ]
    .iter()
    .filter_map(|f| std::fs::read_to_string(f).ok())
    .map(|t| steam::running_app_id(&t))
    .find(|a| *a != 0)
    .unwrap_or(0)
}

/// Ermittelt den Steam-Ordner: Override aus den Einstellungen, sonst Registry, sonst Standardpfade.
pub fn resolve_steam_dir(custom: &str) -> Option<PathBuf> {
    let custom = custom.trim();
    if !custom.is_empty() {
        let p = PathBuf::from(custom);
        return steam::is_steam_dir(&p).then_some(p);
    }
    registry_steam_path()
        .into_iter()
        .chain(steam::default_steam_dirs())
        .find(|p| steam::is_steam_dir(p))
}

impl Detector {
    pub fn new() -> Self {
        Self {
            steam_dir: None,
            log_pos: 0,
            state: LogState::default(),
            sys: System::new(),
        }
    }

    /// Setzt den Steam-Ordner; bei Aenderung wird das Log neu eingelesen.
    pub fn set_steam_dir(&mut self, dir: Option<PathBuf>) {
        if self.steam_dir != dir {
            self.steam_dir = dir;
            self.log_pos = 0;
            self.state = LogState::default();
        }
    }

    pub fn detect(&mut self) -> Option<Game> {
        let dir = self.steam_dir.clone()?;
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_exe(UpdateKind::OnlyIfNotSet)
                .with_cmd(UpdateKind::OnlyIfNotSet),
        );

        // 1) Log
        let log = dir.join("logs").join("gameprocess_log.txt");
        let (events, pos, reset) = steam::read_log_since(&log, self.log_pos);
        if reset {
            self.state = LogState::default();
        }
        self.log_pos = pos;
        for e in events {
            self.state.apply(e);
        }
        // Tote PIDs verwerfen (falls "Removed" fehlt, z. B. Absturz)
        let dead: Vec<u32> = self
            .state
            .pids
            .keys()
            .copied()
            .filter(|p| self.sys.process(Pid::from_u32(*p)).is_none())
            .collect();
        for p in dead {
            self.state
                .apply(steam::LogEvent::Removed { app_id: 0, pid: p });
        }
        if let Some(&last_pid) = self.state.order.last() {
            let app_id = self.state.pids[&last_pid];
            let roots: Vec<u32> = self
                .state
                .pids
                .iter()
                .filter(|(_, a)| **a == app_id)
                .map(|(p, _)| *p)
                .collect();
            let pids = self.with_descendants(&roots);
            let name = steam::app_info(&dir, app_id)
                .map(|i| i.name)
                .unwrap_or_else(|| format!("App {app_id}"));
            return Some(Game {
                app_id,
                name,
                pids,
                source: Source::Log,
            });
        }

        // 2) Registry-Fallback
        let app_id = registry_running_app();
        if app_id != 0 {
            let info = steam::app_info(&dir, app_id)?;
            let pids: Vec<u32> = self
                .sys
                .processes()
                .iter()
                // exe im Spielordner; unter Linux/Proton steht der Pfad nur in der Befehlszeile.
                .filter(|(_, p)| {
                    p.exe().is_some_and(|e| e.starts_with(&info.install_dir))
                        || p.cmd()
                            .iter()
                            .any(|a| std::path::Path::new(a).starts_with(&info.install_dir))
                })
                .map(|(pid, _)| pid.as_u32())
                .collect();
            if !pids.is_empty() {
                return Some(Game {
                    app_id,
                    name: info.name,
                    pids,
                    source: Source::Registry,
                });
            }
        }
        None
    }

    fn with_descendants(&self, roots: &[u32]) -> Vec<u32> {
        let mut set: HashSet<u32> = roots.iter().copied().collect();
        loop {
            let before = set.len();
            for (pid, p) in self.sys.processes() {
                if let Some(parent) = p.parent() {
                    if set.contains(&parent.as_u32()) {
                        set.insert(pid.as_u32());
                    }
                }
            }
            if set.len() == before {
                break;
            }
        }
        let mut v: Vec<u32> = set.into_iter().collect();
        v.sort_unstable();
        v
    }
}
