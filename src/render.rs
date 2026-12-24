//! Anzeige auf dem Drehregler als `setFeedback` fuer layouts/volume.json.

use crate::i18n::{Lang, Text};
use base64::Engine;
use serde_json::{json, Value};

const FOREGROUND: &str = "#f2f4f7";
const MUTED: &str = "#98a2b3";
const DISABLED: &str = "#667085";
const ACCENT: &str = "#84adff";

const GAME: &str = r#"<path d="M7.5 6h9c3.5 0 5 3.5 5.5 8 .5 4-3 5.5-5 2.5L15.5 14.5h-7L7 16.5c-2 3-5.5 1.5-5-2.5.5-4.5 2-8 5.5-8z"/><path d="M8 8.5v3.5M6.2 10.2h3.6M15.5 9h.01M17.5 11.5h.01"/>"#;
const SPEAKER: &str = r#"<path d="M3.5 9.5H7l5-4v13l-5-4H3.5z"/><path d="M15.5 9.5a3.6 3.6 0 0 1 0 5M18.3 6.8a7.4 7.4 0 0 1 0 10.4"/>"#;
const SPEAKER_OFF: &str = r#"<path d="M3.5 9.5H7l5-4v13l-5-4H3.5zM16 9.5l5 5M21 9.5l-5 5"/>"#;

/// Laufendes Spiel mit seiner Lautstaerke; `volume` = (Prozent, stumm), `None` = kein Ton.
pub struct Playing<'a> {
    pub name: &'a str,
    /// Spiel-Icon als Data-URI; `None` = allgemeines Gamepad-Symbol
    pub icon: Option<String>,
    pub volume: Option<(u32, bool)>,
}

fn data_uri(svg: &str) -> String {
    let b64 = base64::engine::general_purpose::STANDARD.encode(svg);
    format!("data:image/svg+xml;base64,{b64}")
}

/// Gemeinsamer Hintergrund aller Plugins; ohne ihn waere das Display schwarz.
fn background() -> String {
    data_uri(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100" viewBox="0 0 200 100"><rect width="200" height="100" fill="#14161b"/></svg>"##,
    )
}

fn stroke_icon(color: &str, paths: &str) -> String {
    data_uri(&format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="{color}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{paths}</svg>"#
    ))
}

pub fn feedback(playing: Option<Playing>, lang: Lang) -> Value {
    let hidden = || json!({"enabled": false});
    // Immer alle Felder senden: Das Layout merkt sich sonst den vorigen Stand.
    let mut f = json!({
        "background": background(),
        "state": hidden(), "value": hidden(), "message": hidden(), "bar": hidden(),
    });
    let Some(p) = playing else {
        f["icon"] = json!(stroke_icon(ACCENT, SPEAKER));
        f["label"] = json!("GameFader");
        f["message"] = json!({"enabled": true, "value": lang.t(Text::NoGame)});
        return f;
    };
    f["icon"] = json!(p.icon.unwrap_or_else(|| stroke_icon(ACCENT, GAME)));
    f["label"] = json!(p.name);
    let Some((percent, muted)) = p.volume else {
        f["message"] = json!({"enabled": true, "value": lang.t(Text::NoAudio)});
        return f;
    };
    let (text, color, fill, state) = if muted {
        let text = lang.t(Text::Muted).to_string();
        (text, MUTED, DISABLED, stroke_icon(MUTED, SPEAKER_OFF))
    } else {
        let state = stroke_icon(ACCENT, SPEAKER);
        (format!("{percent}%"), FOREGROUND, ACCENT, state)
    };
    f["state"] = json!({"enabled": true, "value": state});
    f["value"] = json!({"enabled": true, "value": text, "color": color});
    f["bar"] = json!({"enabled": true, "value": percent, "bar_fill_c": fill});
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(volume: Option<(u32, bool)>) -> Value {
        let playing = Playing {
            name: "Spiel",
            icon: None,
            volume,
        };
        feedback(Some(playing), Lang::De)
    }

    #[test]
    fn volume_and_mute() {
        let f = show(Some((65, false)));
        assert_eq!(f["label"], "Spiel");
        assert_eq!(f["value"]["value"], "65%");
        assert_eq!(f["bar"]["value"], 65);
        assert_eq!(f["bar"]["bar_fill_c"], ACCENT);
        assert_eq!(f["message"]["enabled"], false);
        // Stumm: die eingestellte Lautstaerke bleibt als grauer Balken sichtbar
        let f = show(Some((65, true)));
        assert_eq!(f["value"]["value"], "Stumm");
        assert_eq!(f["bar"]["value"], 65);
        assert_eq!(f["bar"]["bar_fill_c"], DISABLED);
    }

    #[test]
    fn hints_replace_value_and_bar() {
        for (f, text) in [
            (show(None), "Kein Ton"),
            (feedback(None, Lang::De), "Kein Spiel"),
        ] {
            assert_eq!(f["message"]["value"], text);
            assert_eq!(f["value"]["enabled"], false);
            assert_eq!(f["bar"]["enabled"], false);
            assert_eq!(f["state"]["enabled"], false);
        }
    }
}
