//! End-to-End-Test: startet das echte Plugin gegen einen Fake-OpenDeck-WebSocket-Server
//! und prueft die Protokoll-Antworten (Registrierung, Anzeige, Fehlerfaelle).

use serde_json::{json, Value};
use std::net::TcpListener;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use tungstenite::{accept, Message};

const ACTION: &str = "io.github.captaincooklp.gamefader.gamevolume";

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(home: Option<&std::path::Path>) -> (tungstenite::WebSocket<std::net::TcpStream>, Kill) {
    start_with(home, "{}")
}

fn start_with(
    home: Option<&std::path::Path>,
    info: &str,
) -> (tungstenite::WebSocket<std::net::TcpStream>, Kill) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_steamvolume"));
    cmd.args([
        "-port",
        &port.to_string(),
        "-pluginUUID",
        "UUID1",
        "-registerEvent",
        "registerPlugin",
        "-info",
        info,
    ])
    .stdout(Stdio::null())
    .stderr(Stdio::null());
    if let Some(h) = home {
        cmd.env("HOME", h);
    }
    let child = Kill(cmd.spawn().unwrap());
    let (s, _) = l.accept().unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    (accept(s).unwrap(), child)
}

fn recv(ws: &mut tungstenite::WebSocket<std::net::TcpStream>) -> Value {
    loop {
        if let Message::Text(t) = ws.read().unwrap() {
            return serde_json::from_str(t.as_str()).unwrap();
        }
    }
}

fn will_appear(ws: &mut tungstenite::WebSocket<std::net::TcpStream>, settings: Value) {
    ws.send(Message::text(
        json!({"event":"willAppear","action":ACTION,"context":"CTX","device":"D",
               "payload":{"settings":settings,"controller":"Encoder","coordinates":{"column":0,"row":0}}})
        .to_string(),
    ))
    .unwrap();
}

#[test]
fn registers_and_shows_no_game() {
    let empty = std::env::temp_dir().join(format!("sv_home_empty_{}", std::process::id()));
    std::fs::create_dir_all(&empty).unwrap();
    let (mut ws, _p) = start(Some(&empty));
    let reg = recv(&mut ws);
    assert_eq!(reg["event"], "registerPlugin");
    assert_eq!(reg["uuid"], "UUID1");

    will_appear(&mut ws, json!({}));
    let fb = recv(&mut ws);
    assert_eq!(fb["event"], "setFeedback");
    assert_eq!(fb["context"], "CTX");
    assert_eq!(fb["payload"]["label"], "GameFader");
    assert_eq!(fb["payload"]["message"]["value"], "No game");
}

#[test]
fn detects_game_from_log_with_custom_steam_dir() {
    let d = std::env::temp_dir().join(format!("sv_steam_{}", std::process::id()));
    let apps = d.join("steamapps");
    std::fs::create_dir_all(&apps).unwrap();
    std::fs::create_dir_all(d.join("logs")).unwrap();
    std::fs::write(
        apps.join("appmanifest_42.acf"),
        "\"AppState\"\n{\n\"name\"\t\"Test Game\"\n\"installdir\"\t\"TG\"\n}",
    )
    .unwrap();
    let ic = apps.parent().unwrap().join("appcache/librarycache/42");
    std::fs::create_dir_all(&ic).unwrap();
    image::RgbImage::from_pixel(32, 32, image::Rgb([10, 200, 10]))
        .save(ic.join("0123456789abcdef0123456789abcdef01234567.png"))
        .unwrap();
    // Der Testprozess selbst dient als "laufendes Spiel" (PID existiert sicher).
    let pid = std::process::id();
    std::fs::write(
        d.join("logs").join("gameprocess_log.txt"),
        format!("[2026-01-01 10:00:00] AppID 42 adding PID {pid} as a tracked process \"\"C:\\x\\tg.exe\"\"\n"),
    )
    .unwrap();

    let (mut ws, _p) = start(None);
    let _ = recv(&mut ws);
    will_appear(
        &mut ws,
        json!({"steamPath": d.to_string_lossy(), "step": 5}),
    );
    let fb = recv(&mut ws);
    assert_eq!(fb["payload"]["label"], "Test Game");
    assert!(fb["payload"]["icon"]
        .as_str()
        .unwrap()
        .starts_with("data:image/png;base64,"));

    // Property-Inspector-Pruefung
    ws.send(Message::text(
        json!({"event":"sendToPlugin","action":ACTION,"context":"CTX",
               "payload":{"cmd":"check","steamPath":d.to_string_lossy()}})
        .to_string(),
    ))
    .unwrap();
    let t = Instant::now();
    loop {
        let m = recv(&mut ws);
        if m["event"] == "sendToPropertyInspector" {
            assert_eq!(m["payload"]["ok"], true);
            assert_eq!(m["payload"]["status"], "ok");
            assert_eq!(m["payload"]["auto"], false);
            assert_eq!(m["payload"]["game"]["name"], "Test Game");
            assert_eq!(m["payload"]["game"]["source"], "log");
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(10));
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn invalid_steam_dir_is_reported() {
    let (mut ws, _p) = start(None);
    let _ = recv(&mut ws);
    will_appear(&mut ws, json!({}));
    ws.send(Message::text(
        json!({"event":"sendToPlugin","action":ACTION,"context":"CTX",
               "payload":{"cmd":"check","steamPath":"/does/not/exist"}})
        .to_string(),
    ))
    .unwrap();
    loop {
        let m = recv(&mut ws);
        if m["event"] == "sendToPropertyInspector" {
            assert_eq!(m["payload"]["ok"], false);
            assert_eq!(m["payload"]["status"], "invalid");
            break;
        }
    }
}

#[test]
fn display_follows_opendeck_language() {
    let empty = std::env::temp_dir().join(format!("sv_home_lang_{}", std::process::id()));
    std::fs::create_dir_all(&empty).unwrap();
    for (info, title) in [
        (r#"{"application":{"language":"de"}}"#, "Kein Spiel"),
        (r#"{"application":{"language":"pt-BR"}}"#, "Sem jogo"),
        (r#"{"application":{"language":"uk"}}"#, "Немає гри"),
        (r#"{"application":{"language":"fr"}}"#, "No game"),
    ] {
        let (mut ws, _p) = start_with(Some(&empty), info);
        let _ = recv(&mut ws);
        will_appear(&mut ws, json!({}));
        assert_eq!(
            recv(&mut ws)["payload"]["message"]["value"],
            title,
            "{info}"
        );
    }
}

#[test]
fn default_steam_dir_is_detected_for_empty_path() {
    // Standardbibliothek: $HOME/.steam/steam (Linux-Pfad; unter Windows Registry/Programme)
    let home = std::env::temp_dir().join(format!("sv_home_auto_{}", std::process::id()));
    let steam = home.join(".steam/steam");
    std::fs::create_dir_all(steam.join("steamapps")).unwrap();
    let (mut ws, _p) = start(Some(&home));
    let _ = recv(&mut ws);
    will_appear(&mut ws, json!({}));
    ws.send(Message::text(
        json!({"event":"sendToPlugin","action":ACTION,"context":"CTX",
               "payload":{"cmd":"check","steamPath":""}})
        .to_string(),
    ))
    .unwrap();
    loop {
        let m = recv(&mut ws);
        if m["event"] == "sendToPropertyInspector" {
            assert_eq!(m["payload"]["ok"], true);
            assert_eq!(m["payload"]["auto"], true);
            assert_eq!(m["payload"]["path"], steam.to_string_lossy().as_ref());
            assert_eq!(m["payload"]["status"], "nolog");
            break;
        }
    }
}
