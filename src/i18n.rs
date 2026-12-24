//! Uebersetzung der Texte, die das Plugin selbst auf dem Display anzeigt.
//! Sprachen wie in OpenDeck (translations/): en, de, ko, pt_BR, sv, uk. Fallback: Englisch.
//! Der Property Inspector hat seine eigene Tabelle (pi/index.html).

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    En,
    De,
    Ko,
    PtBr,
    Sv,
    Uk,
}

#[derive(Clone, Copy)]
pub enum Text {
    NoGame,
    Muted,
    NoAudio,
}

impl Lang {
    /// Aus Sprachcodes wie "de", "de-DE", "pt_BR", "pt-br", "ko_KR".
    pub fn parse(code: &str) -> Lang {
        let c = code.trim().to_ascii_lowercase().replace('-', "_");
        let base = c.split('_').next().unwrap_or("");
        match base {
            "de" => Lang::De,
            "ko" => Lang::Ko,
            "pt" => Lang::PtBr,
            "sv" => Lang::Sv,
            "uk" => Lang::Uk,
            _ => Lang::En,
        }
    }

    /// Sprache aus dem `-info`-JSON, das OpenDeck beim Start uebergibt.
    pub fn from_info(info: &str) -> Lang {
        serde_json::from_str::<serde_json::Value>(info)
            .ok()
            .and_then(|v| v["application"]["language"].as_str().map(Lang::parse))
            .unwrap_or_default()
    }

    pub fn t(self, k: Text) -> &'static str {
        use Text::*;
        match (self, k) {
            (Lang::En, NoGame) => "No game",
            (Lang::En, Muted) => "Muted",
            (Lang::En, NoAudio) => "No audio",
            (Lang::De, NoGame) => "Kein Spiel",
            (Lang::De, Muted) => "Stumm",
            (Lang::De, NoAudio) => "Kein Ton",
            (Lang::Ko, NoGame) => "게임 없음",
            (Lang::Ko, Muted) => "음소거",
            (Lang::Ko, NoAudio) => "소리 없음",
            (Lang::PtBr, NoGame) => "Sem jogo",
            (Lang::PtBr, Muted) => "Mudo",
            (Lang::PtBr, NoAudio) => "Sem áudio",
            (Lang::Sv, NoGame) => "Inget spel",
            (Lang::Sv, Muted) => "Ljud av",
            (Lang::Sv, NoAudio) => "Inget ljud",
            (Lang::Uk, NoGame) => "Немає гри",
            (Lang::Uk, Muted) => "Звук вимкнено",
            (Lang::Uk, NoAudio) => "Немає звуку",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_codes() {
        assert_eq!(Lang::parse("de"), Lang::De);
        assert_eq!(Lang::parse("de-DE"), Lang::De);
        assert_eq!(Lang::parse("pt_BR"), Lang::PtBr);
        assert_eq!(Lang::parse("pt-br"), Lang::PtBr);
        assert_eq!(Lang::parse("ko_KR"), Lang::Ko);
        assert_eq!(Lang::parse("sv"), Lang::Sv);
        assert_eq!(Lang::parse("uk"), Lang::Uk);
        assert_eq!(Lang::parse("fr"), Lang::En);
        assert_eq!(Lang::parse(""), Lang::En);
    }

    #[test]
    fn reads_info_json() {
        assert_eq!(
            Lang::from_info(r#"{"application":{"language":"sv"}}"#),
            Lang::Sv
        );
        assert_eq!(Lang::from_info("{}"), Lang::En);
        assert_eq!(Lang::from_info("kaputt"), Lang::En);
    }
}
