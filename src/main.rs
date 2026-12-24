//! GameFader: OpenDeck-Plugin. Drehregler steuert die Lautstaerke des laufenden Steam-Spiels.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod audio;
mod game;
mod i18n;
mod icon;
mod render;
mod steam;

use game::{Detector, Game};
use i18n::Lang;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::TcpStream;
use std::time::{Duration, Instant};
use tungstenite::{stream::MaybeTlsStream, Message, WebSocket};

const ACTION_UUID: &str = "io.github.captaincooklp.gamefader.gamevolume";

#[derive(Clone)]
struct Cfg {
    steam_path: String,
    step: u32, // Prozentpunkte pro Raster
    press_mute: bool,
    show_icon: bool,
}

impl Cfg {
    fn from(v: &Value) -> Self {
        Cfg {
            steam_path: v["steamPath"].as_str().unwrap_or("").to_string(),
            step: v["step"]
                .as_u64()
                .map(|s| s.clamp(1, 25) as u32)
                .unwrap_or(5),
            press_mute: v["press"].as_str().unwrap_or("mute") == "mute",
            show_icon: v["showIcon"].as_bool().unwrap_or(true),
        }
    }
}

struct App {
    ws: WebSocket<MaybeTlsStream<TcpStream>>,
    actions: HashMap<String, Cfg>, // context -> Einstellungen
    det: Detector,
    game: Option<Game>,
    last_shown: HashMap<String, Value>, // context -> zuletzt gesendete Anzeige
    lang: Lang,
    icons: HashMap<u32, Option<String>>, // AppID -> Data-URI (einmal geladen)
}

impl App {
    fn send(&mut self, v: Value) {
        let _ = self.ws.send(Message::text(v.to_string()));
    }

    fn apply_steam_dir(&mut self) {
        let custom = self
            .actions
            .values()
            .map(|c| c.steam_path.clone())
            .find(|p| !p.trim().is_empty())
            .unwrap_or_default();
        self.det.set_steam_dir(game::resolve_steam_dir(&custom));
    }

    fn refresh_game(&mut self) {
        self.game = self.det.detect();
    }

    fn feedback(&mut self, ctx: &str) {
        let show_icon = self.actions.get(ctx).is_none_or(|c| c.show_icon);
        let icon = match &self.game {
            Some(g) if show_icon && g.app_id != 0 => self.icon_for(g.app_id),
            _ => None,
        };
        let playing = self.game.as_ref().map(|g| render::Playing {
            name: &g.name,
            icon,
            volume: audio::get(&g.pids).map(|v| ((v.level * 100.0).round() as u32, v.muted)),
        });
        let mut payload = render::feedback(playing, self.lang);
        let last = self.last_shown.insert(ctx.to_string(), payload.clone());
        if last.as_ref() == Some(&payload) {
            return;
        }
        // Das Icon ist das groesste Feld, beim Drehen aendert es sich nicht.
        if last.is_some_and(|l| l["icon"] == payload["icon"]) {
            if let Some(p) = payload.as_object_mut() {
                p.remove("icon");
            }
        }
        self.send(json!({"event":"setFeedback","context":ctx,"payload":payload}));
    }

    fn icon_for(&mut self, app_id: u32) -> Option<String> {
        if let Some(c) = self.icons.get(&app_id) {
            return c.clone();
        }
        let loaded = self
            .det
            .steam_dir
            .as_deref()
            .and_then(|d| icon::load(d, app_id));
        self.icons.insert(app_id, loaded.clone());
        loaded
    }

    fn feedback_all(&mut self) {
        let ctxs: Vec<String> = self.actions.keys().cloned().collect();
        for c in ctxs {
            self.feedback(&c);
        }
    }

    fn rotate(&mut self, ctx: &str, ticks: i64) {
        let Some(cfg) = self.actions.get(ctx).cloned() else {
            return;
        };
        self.refresh_game();
        if let Some(g) = &self.game {
            if let Some(v) = audio::get(&g.pids) {
                let new = (v.level + ticks as f32 * cfg.step as f32 / 100.0).clamp(0.0, 1.0);
                // Beim Drehen ein Stummschalten aufheben, wenn lauter gedreht wird.
                let unmute = if v.muted && ticks > 0 {
                    Some(false)
                } else {
                    None
                };
                audio::set(&g.pids, Some(new), unmute);
            }
        }
        self.feedback(ctx);
    }

    fn press(&mut self, ctx: &str) {
        let Some(cfg) = self.actions.get(ctx).cloned() else {
            return;
        };
        if !cfg.press_mute {
            return;
        }
        self.refresh_game();
        if let Some(g) = &self.game {
            if let Some(v) = audio::get(&g.pids) {
                audio::set(&g.pids, None, Some(!v.muted));
            }
        }
        self.feedback(ctx);
    }

    fn handle(&mut self, msg: &str) {
        let Ok(v) = serde_json::from_str::<Value>(msg) else {
            return;
        };
        let ctx = v["context"].as_str().unwrap_or("").to_string();
        let settings = &v["payload"]["settings"];
        match v["event"].as_str().unwrap_or("") {
            "willAppear" | "didReceiveSettings" if v["action"] == ACTION_UUID => {
                self.actions.insert(ctx.clone(), Cfg::from(settings));
                self.apply_steam_dir();
                self.refresh_game();
                self.last_shown.remove(&ctx);
                self.feedback(&ctx);
            }
            "willDisappear" => {
                self.actions.remove(&ctx);
                self.last_shown.remove(&ctx);
                self.apply_steam_dir();
            }
            "dialRotate" => {
                let t = v["payload"]["ticks"].as_i64().unwrap_or(0);
                self.rotate(&ctx, t);
            }
            "dialDown" => self.press(&ctx),
            "sendToPlugin" if v["payload"]["cmd"] == "check" => {
                let input = v["payload"]["steamPath"].as_str().unwrap_or("");
                let resolved = game::resolve_steam_dir(input);
                let (ok, path, status) = match &resolved {
                    Some(p) => {
                        let log = p.join("logs").join("gameprocess_log.txt").is_file();
                        (
                            true,
                            p.display().to_string(),
                            if log { "ok" } else { "nolog" },
                        )
                    }
                    None => (false, String::new(), "invalid"),
                };
                // Anzeige im Property Inspector uebersetzt anhand dieser Codes.
                let game = self.game.as_ref().map(|g| {
                    json!({"name": g.name, "source": match g.source {
                        game::Source::Log => "log",
                        game::Source::Registry => "registry",
                    }})
                });
                self.send(
                    json!({"event":"sendToPropertyInspector","action":v["action"],"context":ctx,
                    "payload":{"ok":ok,"path":path,"auto":input.trim().is_empty(),
                               "status":status,"game":game}}),
                );
            }
            _ => {}
        }
    }
}

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(port), Some(uuid), Some(reg)) = (
        arg(&args, "-port"),
        arg(&args, "-pluginUUID"),
        arg(&args, "-registerEvent"),
    ) else {
        eprintln!(
            "Aufruf durch OpenDeck: steamvolume -port N -pluginUUID U -registerEvent E -info J"
        );
        std::process::exit(1);
    };

    let (mut ws, _) = tungstenite::connect(format!("ws://127.0.0.1:{port}"))
        .expect("WebSocket-Verbindung fehlgeschlagen");
    if let MaybeTlsStream::Plain(s) = ws.get_mut() {
        let _ = s.set_read_timeout(Some(Duration::from_millis(250)));
    }
    let _ = ws.send(Message::text(json!({"event":reg,"uuid":uuid}).to_string()));

    let lang = Lang::from_info(&arg(&args, "-info").unwrap_or_default());
    let mut app = App {
        ws,
        lang,
        actions: HashMap::new(),
        det: Detector::new(),
        game: None,
        last_shown: HashMap::new(),
        icons: HashMap::new(),
    };
    let mut last_tick = Instant::now();
    loop {
        match app.ws.read() {
            Ok(Message::Text(t)) => app.handle(t.as_str()),
            Ok(Message::Close(_)) => break,
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(_) => break,
        }
        if last_tick.elapsed() >= Duration::from_secs(1) {
            last_tick = Instant::now();
            if !app.actions.is_empty() {
                app.refresh_game();
                app.feedback_all();
            }
        }
    }
}
