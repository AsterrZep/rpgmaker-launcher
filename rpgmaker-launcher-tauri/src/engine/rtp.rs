// ============================================================
//  RPG Maker Launcher - Detección de RTP (Run Time Package)
// ============================================================
// XP / VX / VX Ace usan recursos compartidos (RTP). Si faltan,
// el juego arranca sin gráficos o sonidos. Este módulo lee los
// nombres desde Game.ini / RPG_RT.ini y busca esas carpetas en
// la carpeta configurada, en la carpeta del lanzador y en rutas
// conocidas (Wine, sistema).
// ============================================================

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Estado de los RTP para un juego.
#[derive(Debug, Clone, serde::Serialize)]
pub struct RtpStatus {
    /// El motor necesita RTP.
    pub required: bool,
    /// Se encontraron todos los RTP necesarios.
    pub found: bool,
    /// Nombres de RTP que pide el juego.
    pub names: Vec<String>,
    /// Nombres que no se encontraron.
    pub missing: Vec<String>,
    /// Rutas de las carpetas RTP encontradas.
    pub paths: Vec<String>,
    /// Carpeta recomendada del lanzador para colocar los RTP.
    pub search_dir: String,
    /// Carpeta configurada por el usuario (si existe).
    pub rtp_dir: Option<String>,
}

/// Indica si el motor usa paquetes RTP.
pub fn engine_uses_rtp(engine: &str) -> bool {
    matches!(engine, "XP" | "VX" | "VXAce" | "2000-2003")
}

/// Detecta el estado de los RTP de un juego.
///
/// `extra_rtp_dir`: carpeta configurada por el usuario.
/// `data_dir`: carpeta de datos del lanzador (`~/.local/share/rpgmaker-launcher`).
pub fn detect(
    game_dir: &Path,
    engine: &str,
    extra_rtp_dir: Option<&Path>,
    data_dir: &Path,
) -> RtpStatus {
    let search_dir = data_dir.join("rtp");
    let rtp_dir = extra_rtp_dir
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.to_path_buf());

    if !engine_uses_rtp(engine) {
        return RtpStatus {
            required: false,
            found: true,
            names: Vec::new(),
            missing: Vec::new(),
            paths: Vec::new(),
            search_dir: search_dir.to_string_lossy().to_string(),
            rtp_dir: rtp_dir.map(|p| p.to_string_lossy().to_string()),
        };
    }

    let names = rtp_names(game_dir, engine);
    if names.is_empty() {
        // 2000/2003 sin nombres declarados: no mostrar aviso.
        return RtpStatus {
            required: false,
            found: true,
            names: Vec::new(),
            missing: Vec::new(),
            paths: Vec::new(),
            search_dir: search_dir.to_string_lossy().to_string(),
            rtp_dir: rtp_dir.map(|p| p.to_string_lossy().to_string()),
        };
    }

    let mut found_paths: Vec<String> = Vec::new();
    let mut missing: Vec<String> = Vec::new();

    for name in &names {
        match find_rtp_dir(name, engine, &search_dir, rtp_dir.as_deref()) {
            Some(path) => {
                let s = path.to_string_lossy().to_string();
                if !found_paths.contains(&s) {
                    found_paths.push(s);
                }
            }
            None => missing.push(name.clone()),
        }
    }

    RtpStatus {
        required: true,
        found: missing.is_empty(),
        names,
        missing,
        paths: found_paths,
        search_dir: search_dir.to_string_lossy().to_string(),
        rtp_dir: rtp_dir.map(|p| p.to_string_lossy().to_string()),
    }
}

/// Lee los nombres de RTP del juego y aplica un valor por defecto por motor.
fn rtp_names(game_dir: &Path, engine: &str) -> Vec<String> {
    let ini_name = if engine == "2000-2003" {
        "RPG_RT.ini"
    } else {
        "Game.ini"
    };

    let mut names: Vec<String> = Vec::new();
    if let Some(content) = read_ini_text(&game_dir.join(ini_name)) {
        for line in content.lines() {
            let line = line.trim();
            if line.starts_with(';') || line.starts_with('#') || line.starts_with('[') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key_lower = key.trim().to_ascii_lowercase();
            if is_rtp_key(&key_lower) {
                let value = value.trim().trim_matches('"').trim();
                if !value.is_empty() && !names.iter().any(|n| n == value) {
                    names.push(value.to_string());
                }
            }
        }
    }

    if names.is_empty() && engine != "2000-2003" {
        let default_name = match engine {
            "XP" => "Standard",
            "VX" => "RPGVX",
            "VXAce" => "RPGVXAce",
            _ => "",
        };
        if !default_name.is_empty() {
            names.push(default_name.to_string());
        }
    }

    names
}

fn is_rtp_key(key_lower: &str) -> bool {
    if key_lower == "rtp" {
        return true;
    }
    key_lower
        .strip_prefix("rtp")
        .map(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
        .unwrap_or(false)
}

fn read_ini_text(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    // Los .ini de RPG Maker suelen venir en UTF-8, UTF-16 o Windows-1252.
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return Some(String::from_utf16_lossy(&u16s));
    }
    if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return Some(String::from_utf16_lossy(&u16s));
    }
    let text = String::from_utf8_lossy(&bytes);
    let text = text.trim_start_matches('\u{FEFF}');
    Some(text.to_string())
}

/// Busca una carpeta RTP por nombre y comprueba que tenga la estructura esperada.
fn find_rtp_dir(
    name: &str,
    engine: &str,
    search_dir: &Path,
    extra_rtp_dir: Option<&Path>,
) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Some(extra) = extra_rtp_dir {
        candidates.push(extra.join(name));
        // Si el usuario elige directamente la carpeta del RTP.
        candidates.push(extra.to_path_buf());
    }

    candidates.push(search_dir.join(name));
    candidates.push(PathBuf::from("/usr/share/rtp").join(name));
    candidates.push(PathBuf::from("/usr/local/share/rtp").join(name));
    candidates.push(PathBuf::from("/opt/rtp").join(name));

    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        candidates.push(home.join(".local/share/rtp").join(name));
        candidates.extend(wine_candidates(&home, name, engine));
    }

    for candidate in candidates {
        if looks_like_rtp(&candidate, engine) {
            return Some(candidate);
        }
    }
    None
}

/// Rutas típicas de Wine donde se instalan los RTP en Windows.
fn wine_candidates(home: &Path, name: &str, engine: &str) -> Vec<PathBuf> {
    let enterbrain = [
        home.join(".wine/drive_c/Program Files (x86)/Common Files/Enterbrain"),
        home.join(".wine/drive_c/Program Files/Common Files/Enterbrain"),
    ];
    let mut out = Vec::new();
    for base in enterbrain {
        out.push(base.join("RGSS").join(name));
        out.push(base.join("RGSS2").join(name));
        out.push(base.join("RGSS3").join(name));
        if name == "Standard" || engine == "XP" {
            out.push(base.join("RGSS/Standard"));
        }
        if name == "RPGVX" || engine == "VX" {
            out.push(base.join("RGSS2/RTP"));
        }
        if name == "RPGVXAce" || engine == "VXAce" {
            out.push(base.join("RGSS3/RTP"));
        }
    }
    out
}

/// Comprueba que la carpeta tenga la estructura de un RTP.
fn looks_like_rtp(dir: &Path, engine: &str) -> bool {
    if !dir.is_dir() {
        return false;
    }
    if engine == "2000-2003" {
        let markers = [
            "CharSet", "ChipSet", "FaceSet", "Battle", "Backdrop", "Music", "Sound",
        ];
        let count = markers
            .iter()
            .filter(|m| dir.join(m).is_dir())
            .count();
        return count >= 2;
    }
    dir.join("Audio").is_dir() && dir.join("Graphics").is_dir()
}

/// Escribe un `mkxp.json` temporal con `gameFolder` y `RTP` absolutos para
/// que mkxp-z cargue el RTP sin tocar los archivos del juego.
/// Devuelve la carpeta que debe usarse como directorio de trabajo.
pub fn write_mkxp_wrapper(
    config_root: &Path,
    game_name: &str,
    game_dir: &Path,
    rtp_paths: &[String],
) -> Option<PathBuf> {
    if rtp_paths.is_empty() {
        return None;
    }
    let dir = config_root.join(crate::engine::translator::safe_game_file(game_name));
    std::fs::create_dir_all(&dir).ok()?;

    let game_folder = std::fs::canonicalize(game_dir).unwrap_or_else(|_| game_dir.to_path_buf());
    let rtps: Vec<String> = rtp_paths
        .iter()
        .map(|p| {
            std::fs::canonicalize(p)
                .unwrap_or_else(|_| PathBuf::from(p))
                .to_string_lossy()
                .to_string()
        })
        .collect();

    let json = serde_json::json!({
        "gameFolder": game_folder.to_string_lossy(),
        "RTP": rtps,
    });
    let content = serde_json::to_string_pretty(&json).ok()?;
    std::fs::write(dir.join("mkxp.json"), content).ok()?;
    Some(dir)
}

/// Devuelve los nombres únicos de todos los RTP detectados (para pruebas y UI).
#[allow(dead_code)]
pub fn unique_names<'a>(statuses: impl IntoIterator<Item = &'a RtpStatus>) -> Vec<String> {
    let mut set = BTreeSet::new();
    for s in statuses {
        for n in &s.names {
            set.insert(n.clone());
        }
    }
    set.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "rpg-rtp-test-{}-{}",
            tag,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn make_fake_rtp(dir: &Path) {
        std::fs::create_dir_all(dir.join("Graphics")).unwrap();
        std::fs::create_dir_all(dir.join("Audio")).unwrap();
    }

    #[test]
    fn test_detect_not_required_for_web_engines() {
        let base = temp_dir("web");
        let game = base.join("game");
        std::fs::create_dir_all(&game).unwrap();
        let st = detect(&game, "MV", None, &base.join("data"));
        assert!(!st.required);
        assert!(st.found);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn test_detect_found_from_configured_folder() {
        let base = temp_dir("found");
        let game = base.join("game");
        let rtp = base.join("rtp");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("Game.ini"), "[Game]\nRTP1=Standard\nTitle=Demo\n").unwrap();
        make_fake_rtp(&rtp.join("Standard"));

        let st = detect(&game, "XP", Some(&rtp), &base.join("data"));
        assert!(st.required);
        assert!(st.found);
        assert_eq!(st.names, vec!["Standard".to_string()]);
        assert_eq!(st.paths.len(), 1);
        assert!(st.paths[0].ends_with("Standard"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn test_detect_missing_lists_names_and_search_dir() {
        let base = temp_dir("missing");
        let game = base.join("game");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("Game.ini"), "RTP1=RPGVXAce\n").unwrap();

        let data_dir = base.join("data");
        let st = detect(&game, "VXAce", None, &data_dir);
        assert!(st.required);
        assert!(!st.found);
        assert_eq!(st.missing, vec!["RPGVXAce".to_string()]);
        assert_eq!(st.search_dir, data_dir.join("rtp").to_string_lossy());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn test_detect_uses_default_name_when_ini_has_no_rtp() {
        let base = temp_dir("default");
        let game = base.join("game");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("Game.ini"), "[Game]\nTitle=Demo\n").unwrap();

        let st = detect(&game, "VX", None, &base.join("data"));
        assert_eq!(st.names, vec!["RPGVX".to_string()]);
        assert!(!st.found);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn test_detect_accepts_rtp_folder_itself() {
        let base = temp_dir("self");
        let game = base.join("game");
        let rtp = base.join("mi_rtp");
        std::fs::create_dir_all(&game).unwrap();
        make_fake_rtp(&rtp);
        let st = detect(&game, "XP", Some(&rtp), &base.join("data"));
        assert!(st.found);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn test_detect_2003_only_when_ini_declares_rtp() {
        let base = temp_dir("2003");
        let game = base.join("game");
        std::fs::create_dir_all(&game).unwrap();
        let st = detect(&game, "2000-2003", None, &base.join("data"));
        assert!(!st.required);

        std::fs::write(game.join("RPG_RT.ini"), "RTP=2000\n").unwrap();
        let st = detect(&game, "2000-2003", None, &base.join("data"));
        assert!(st.required);
        assert_eq!(st.names, vec!["2000".to_string()]);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn test_write_mkxp_wrapper_creates_valid_json() {
        let base = temp_dir("wrapper");
        let game = base.join("game");
        let rtp = base.join("rtp/Standard");
        std::fs::create_dir_all(&game).unwrap();
        make_fake_rtp(&rtp);

        let dir = write_mkxp_wrapper(
            &base.join("run"),
            "Demo: juego",
            &game,
            &[rtp.to_string_lossy().to_string()],
        )
        .expect("wrapper");
        let raw = std::fs::read_to_string(dir.join("mkxp.json")).unwrap();
        let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(v["RTP"][0].as_str().unwrap(), rtp.to_string_lossy());
        assert_eq!(v["gameFolder"].as_str().unwrap(), game.to_string_lossy());
        let _ = std::fs::remove_dir_all(&base);
    }
}
