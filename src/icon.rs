//! Spiel-Icon aus dem Steam-Bibliothekscache laden und fuer das Display aufbereiten.
//!
//! Der Cache-Aufbau unterscheidet sich je nach Steam-Version, deshalb wird nach mehreren
//! bekannten Namen gesucht (siehe `candidates`).

use base64::Engine;
use std::path::{Path, PathBuf};

const SIZE: u32 = 72;

fn is_image(p: &Path) -> bool {
    matches!(
        p.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref(),
        Some("jpg" | "jpeg" | "png")
    )
}

fn is_hash_name(p: &Path) -> bool {
    p.file_stem()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.len() == 40 && s.chars().all(|c| c.is_ascii_hexdigit()))
}

/// Alle Bilddateien unter `dir` bis zu einer Tiefe von 2.
fn images_in(dir: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if depth > 0 {
                images_in(&p, depth - 1, out);
            }
        } else if is_image(&p) {
            out.push(p);
        }
    }
}

/// Kandidaten in Prioritaetsreihenfolge: kleines Icon zuerst, dann groessere Bilder.
pub fn candidates(steam_dir: &Path, app_id: u32) -> Vec<PathBuf> {
    let cache = steam_dir.join("appcache").join("librarycache");
    let mut v = Vec::new();
    // Aeltere Steam-Versionen
    for ext in ["jpg", "png"] {
        v.push(cache.join(format!("{app_id}_icon.{ext}")));
    }
    // Neuere Versionen: Ordner pro AppID
    let mut found = Vec::new();
    images_in(&cache.join(app_id.to_string()), 2, &mut found);
    found.sort();
    // 1. Icon mit Hash-Dateiname (40 Hex-Zeichen)
    v.extend(found.iter().filter(|p| is_hash_name(p)).cloned());
    // 2. bekannte Bilder
    for name in [
        "library_capsule",
        "library_600x900",
        "logo",
        "header",
        "library_hero",
    ] {
        v.extend(
            found
                .iter()
                .filter(|p| p.file_stem().and_then(|s| s.to_str()) == Some(name))
                .cloned(),
        );
    }
    // 3. alles uebrige
    v.extend(found);
    v.push(cache.join(format!("{app_id}_library_600x900.jpg")));
    v.push(cache.join(format!("{app_id}_header.jpg")));
    v.retain(|p| p.is_file());
    v
}

/// Bild laden, quadratisch zuschneiden, verkleinern, als PNG-Data-URI kodieren.
pub fn encode(path: &Path) -> Option<String> {
    let img = image::open(path).ok()?;
    let img = img.resize_to_fill(SIZE, SIZE, image::imageops::FilterType::Lanczos3);
    let mut buf = std::io::Cursor::new(Vec::new());
    img.write_to(&mut buf, image::ImageFormat::Png).ok()?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(buf.into_inner());
    Some(format!("data:image/png;base64,{b64}"))
}

/// Erstes ladbares Icon fuer die App.
pub fn load(steam_dir: &Path, app_id: u32) -> Option<String> {
    candidates(steam_dir, app_id).iter().find_map(|p| encode(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(path: &Path, w: u32, h: u32) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        image::RgbImage::from_pixel(w, h, image::Rgb([200, 30, 30]))
            .save(path)
            .unwrap();
    }

    #[test]
    fn prefers_hash_icon_in_new_layout() {
        let d = std::env::temp_dir().join(format!("sv_icon_{}", std::process::id()));
        let app = d.join("appcache/librarycache/55");
        png(&app.join("header.png"), 460, 215);
        png(
            &app.join("0123456789abcdef0123456789abcdef01234567.png"),
            32,
            32,
        );
        let c = candidates(&d, 55);
        assert!(is_hash_name(&c[0]), "{c:?}");
        let uri = load(&d, 55).unwrap();
        assert!(uri.starts_with("data:image/png;base64,"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn supports_old_layout_and_missing() {
        let d = std::env::temp_dir().join(format!("sv_icon_old_{}", std::process::id()));
        png(&d.join("appcache/librarycache/9_icon.png"), 64, 64);
        assert!(load(&d, 9).is_some());
        assert!(load(&d, 10).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn output_is_square_png() {
        let d = std::env::temp_dir().join(format!("sv_icon_sq_{}", std::process::id()));
        let f = d.join("x.png");
        png(&f, 600, 900);
        let uri = encode(&f).unwrap();
        let raw = base64::engine::general_purpose::STANDARD
            .decode(uri.trim_start_matches("data:image/png;base64,"))
            .unwrap();
        let img = image::load_from_memory(&raw).unwrap();
        assert_eq!((img.width(), img.height()), (SIZE, SIZE));
        let _ = std::fs::remove_dir_all(&d);
    }
}
