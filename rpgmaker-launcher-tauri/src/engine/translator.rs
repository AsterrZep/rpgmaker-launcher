// ============================================================
//  RPG Maker Launcher - Game Text Extractor & Translator
// ============================================================
// Extrae los textos traducibles de juegos RPG Maker MV/MZ
// (datos JSON en data/): términos del sistema, base de datos,
// nombres de mapas y diálogos/opciones de eventos.
//
// Las traducciones se guardan aparte (data_dir/translations)
// y se aplican al vuelo: el GameServer sirve una versión
// parcheada de data/*.json sin modificar los archivos del juego.
// ============================================================

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

pub const TRANSLATIONS_DIR: &str = "translations";

/// Archivo de traducción de un juego (original -> traducción)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranslationFile {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub game: String,
    #[serde(default)]
    pub target_lang: String,
    #[serde(default)]
    pub entries: BTreeMap<String, String>,
    #[serde(default)]
    pub updated_at: u64,
}

fn default_version() -> u32 {
    1
}

impl Default for TranslationFile {
    fn default() -> Self {
        Self {
            version: 1,
            game: String::new(),
            target_lang: String::new(),
            entries: BTreeMap::new(),
            updated_at: 0,
        }
    }
}

/// Un texto único que aparece en el juego (agrupado por texto original)
#[derive(Debug, Clone, Serialize)]
pub struct TextEntry {
    pub original: String,
    pub translation: String,
    pub count: usize,
    pub kind: String,
    pub contexts: Vec<String>,
}

/// Vista que consume el frontend
#[derive(Debug, Clone, Serialize)]
pub struct TranslationView {
    pub supported: bool,
    pub entries: Vec<TextEntry>,
    pub total: usize,
    pub translated: usize,
    pub target_lang: String,
    pub has_translation: bool,
    pub message: Option<String>,
}

/// Ocurrencia interna (archivo + puntero JSON + texto original)
#[derive(Debug, Clone)]
pub struct TextOccurrence {
    pub file: String,
    pub pointer: String,
    pub original: String,
    pub kind: &'static str,
    pub context: String,
}

// ── Punteros JSON (RFC 6901) ─────────────────────────────

fn esc(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

fn unesc(token: &str) -> String {
    token.replace("~1", "/").replace("~0", "~")
}

// ── Rutas y archivos de traducción ────────────────────────

/// Nombre de archivo seguro para un juego
pub fn safe_game_file(game_name: &str) -> String {
    let s: String = game_name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let s = s.trim_matches('_').to_string();
    if s.is_empty() {
        "game".to_string()
    } else {
        s
    }
}

pub fn translation_path(translations_dir: &Path, game_name: &str) -> PathBuf {
    translations_dir.join(format!("{}.json", safe_game_file(game_name)))
}

/// Carga el archivo de traducción de un juego (o lo crea vacío)
pub fn load_translation(translations_dir: &Path, game_name: &str) -> TranslationFile {
    let path = translation_path(translations_dir, game_name);
    let mut tf: TranslationFile = std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    tf.version = 1;
    if tf.game.is_empty() {
        tf.game = game_name.to_string();
    }
    tf
}

/// Guarda el archivo de traducción de forma atómica (filtra vacíos)
pub fn save_translation(
    translations_dir: &Path,
    game_name: &str,
    tf: &TranslationFile,
) -> Result<TranslationFile, String> {
    std::fs::create_dir_all(translations_dir).map_err(|e| format!("No se pudo crear carpeta: {}", e))?;
    let mut clean = tf.clone();
    clean.version = 1;
    clean.game = game_name.to_string();
    clean.entries.retain(|_, v| !v.trim().is_empty());
    clean.updated_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    let path = translation_path(translations_dir, game_name);
    let tmp = path.with_extension("json.tmp");
    let content = serde_json::to_string_pretty(&clean).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, content).map_err(|e| format!("No se pudo escribir: {}", e))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("No se pudo guardar: {}", e))?;
    Ok(clean)
}

/// Textos originales -> traducción para un juego
pub fn load_entries(translations_dir: &Path, game_name: &str) -> BTreeMap<String, String> {
    load_translation(translations_dir, game_name).entries
}

/// Archivo del glosario global (término original -> traducción preferida)
pub const GLOSSARY_FILE: &str = "glossary.json";

/// Carga el glosario global; vacío si no existe o está dañado.
pub fn load_glossary(translations_dir: &Path) -> BTreeMap<String, String> {
    std::fs::read_to_string(translations_dir.join(GLOSSARY_FILE))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// Guarda el glosario global de forma atómica (filtra vacíos y recorta espacios).
pub fn save_glossary(
    translations_dir: &Path,
    entries: &BTreeMap<String, String>,
) -> Result<usize, String> {
    std::fs::create_dir_all(translations_dir)
        .map_err(|e| format!("No se pudo crear carpeta: {}", e))?;
    let clean: BTreeMap<String, String> = entries
        .iter()
        .filter(|(k, v)| !k.trim().is_empty() && !v.trim().is_empty())
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect();
    let path = translations_dir.join(GLOSSARY_FILE);
    let tmp = path.with_extension("json.tmp");
    let content = serde_json::to_string_pretty(&clean).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, content).map_err(|e| format!("No se pudo escribir: {}", e))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("No se pudo guardar: {}", e))?;
    Ok(clean.len())
}

/// Memoria de traducción: textos ya traducidos en otros juegos al mismo idioma.
pub fn collect_memory(
    translations_dir: &Path,
    exclude_game: &str,
    target_lang: &str,
) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let Ok(rd) = std::fs::read_dir(translations_dir) else {
        return out;
    };
    let exclude = format!("{}.json", safe_game_file(exclude_game));
    let lang = target_lang.trim().to_ascii_lowercase();
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name == GLOSSARY_FILE || name == exclude || !name.ends_with(".json") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(entry.path()) else {
            continue;
        };
        let Ok(tf) = serde_json::from_str::<TranslationFile>(&text) else {
            continue;
        };
        if tf.target_lang.trim().to_ascii_lowercase() != lang {
            continue;
        }
        for (k, v) in tf.entries {
            if !k.trim().is_empty() && !v.trim().is_empty() {
                out.entry(k).or_insert(v);
            }
        }
    }
    out
}

// ── Extracción ───────────────────────────────────────────

fn push_occ(
    occ: &mut Vec<TextOccurrence>,
    rel: &str,
    pointer: String,
    text: &str,
    kind: &'static str,
    ctx: &str,
    extra: &str,
) {
    if text.trim().is_empty() {
        return;
    }
    let context = if extra.is_empty() {
        ctx.to_string()
    } else {
        format!("{} · {}", ctx, extra)
    };
    occ.push(TextOccurrence {
        file: rel.to_string(),
        pointer,
        original: text.to_string(),
        kind,
        context,
    });
}

fn walk_strings<F: FnMut(String, &str)>(value: &Value, prefix: &str, f: &mut F) {
    match value {
        Value::String(s) => f(prefix.to_string(), s),
        Value::Array(arr) => {
            for (i, v) in arr.iter().enumerate() {
                walk_strings(v, &format!("{}/{}", prefix, i), f);
            }
        }
        Value::Object(map) => {
            for (k, v) in map {
                walk_strings(v, &format!("{}/{}", prefix, esc(k)), f);
            }
        }
        _ => {}
    }
}

/// Extrae todas las ocurrencias de texto de un juego MV/MZ.
/// Devuelve vacío si no hay carpeta data/ con JSON válidos.
pub fn extract_occurrences(game_root: &Path) -> Vec<TextOccurrence> {
    let data_dir = game_root.join("data");
    let mut occ = Vec::new();
    let Ok(rd) = std::fs::read_dir(&data_dir) else {
        return occ;
    };

    let mut files: Vec<PathBuf> = rd
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("json"))
                    .unwrap_or(false)
        })
        .collect();
    files.sort();

    for file in files {
        let Some(name) = file.file_name().and_then(|n| n.to_str()).map(|s| s.to_string()) else {
            continue;
        };
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let Ok(json) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let rel = format!("data/{}", name);

        match name.as_str() {
            "System.json" => extract_system(&json, &rel, &mut occ),
            "MapInfos.json" => extract_map_infos(&json, &rel, &mut occ),
            "CommonEvents.json" => extract_common_events(&json, &rel, &mut occ),
            "Troops.json" => extract_troops(&json, &rel, &mut occ),
            "Actors.json" | "Classes.json" | "Skills.json" | "Items.json" | "Weapons.json"
            | "Armors.json" | "Enemies.json" | "States.json" => {
                extract_database(&json, &name, &rel, &mut occ)
            }
            n if n.starts_with("Map") => extract_map(&json, &name, &rel, &mut occ),
            _ => {}
        }
    }

    occ
}

fn extract_system(json: &Value, rel: &str, occ: &mut Vec<TextOccurrence>) {
    if let Some(title) = json.get("gameTitle").and_then(|v| v.as_str()) {
        push_occ(occ, rel, "/gameTitle".into(), title, "system", "Sistema", "Título del juego");
    }
    if let Some(terms) = json.get("terms") {
        let mut found: Vec<(String, String)> = Vec::new();
        walk_strings(terms, "/terms", &mut |ptr, s| found.push((ptr, s.to_string())));
        for (ptr, s) in found {
            let label = if ptr.starts_with("/terms/messages/") {
                "Mensaje del sistema"
            } else if ptr.starts_with("/terms/basic/") {
                "Término básico"
            } else if ptr.starts_with("/terms/commands/") {
                "Comando de menú"
            } else if ptr.starts_with("/terms/params/") {
                "Parámetro"
            } else if ptr.starts_with("/terms/types/") {
                "Tipo de arma/armadura"
            } else {
                "Término"
            };
            push_occ(occ, rel, ptr, &s, "system", "Sistema", label);
        }
    }
}

fn extract_map_infos(json: &Value, rel: &str, occ: &mut Vec<TextOccurrence>) {
    let Some(arr) = json.as_array() else { return };
    for (i, item) in arr.iter().enumerate() {
        if let Some(name) = item.get("name").and_then(|v| v.as_str()) {
            let id = item.get("id").and_then(|v| v.as_u64()).unwrap_or((i + 1) as u64);
            push_occ(
                occ,
                rel,
                format!("/{}/name", i),
                name,
                "map",
                &format!("Mapa #{}", id),
                "Nombre del mapa",
            );
        }
    }
}

fn extract_database(json: &Value, file_name: &str, rel: &str, occ: &mut Vec<TextOccurrence>) {
    let Some(arr) = json.as_array() else { return };
    let table = file_name.trim_end_matches(".json");
    for (i, item) in arr.iter().enumerate() {
        let Some(obj) = item.as_object() else { continue };
        let id = obj.get("id").and_then(|v| v.as_u64()).unwrap_or((i + 1) as u64);
        for key in [
            "name",
            "description",
            "desc",
            "nickname",
            "profile",
            "message1",
            "message2",
            "message3",
            "message4",
        ] {
            if let Some(text) = obj.get(key).and_then(|v| v.as_str()) {
                let label = match key {
                    "name" => "Nombre",
                    "description" | "desc" => "Descripción",
                    "nickname" => "Apodo",
                    "profile" => "Perfil",
                    _ => "Mensaje de batalla",
                };
                push_occ(
                    occ,
                    rel,
                    format!("/{}/{}", i, key),
                    text,
                    "database",
                    &format!("{} #{}", table, id),
                    label,
                );
            }
        }
    }
}

fn extract_map(json: &Value, file_name: &str, rel: &str, occ: &mut Vec<TextOccurrence>) {
    let map_display = json
        .get("displayName")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let map_number = file_name
        .trim_start_matches("Map")
        .trim_end_matches(".json")
        .trim_start_matches('0');
    let label = match map_display {
        Some(n) => format!("Mapa {} · {}", map_number, n),
        None => format!("Mapa {}", map_number),
    };

    let Some(events) = json.get("events").and_then(|v| v.as_array()) else {
        return;
    };
    for (ei, ev) in events.iter().enumerate() {
        let Some(ev_obj) = ev.as_object() else { continue };
        let ev_id = ev_obj.get("id").and_then(|v| v.as_u64()).unwrap_or((ei + 1) as u64);
        let ev_name = ev_obj
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        let ctx = if ev_name.is_empty() {
            format!("{} · Evento {}", label, ev_id)
        } else {
            format!("{} · {} ({})", label, ev_name, ev_id)
        };
        let Some(pages) = ev_obj.get("pages").and_then(|v| v.as_array()) else {
            continue;
        };
        for (pi, page) in pages.iter().enumerate() {
            let Some(list) = page.get("list").and_then(|v| v.as_array()) else {
                continue;
            };
            let base = format!("/events/{}/pages/{}/list", ei, pi);
            extract_commands(list, &base, &ctx, rel, occ);
        }
    }
}

fn extract_common_events(json: &Value, rel: &str, occ: &mut Vec<TextOccurrence>) {
    let Some(arr) = json.as_array() else { return };
    for (i, item) in arr.iter().enumerate() {
        let Some(obj) = item.as_object() else { continue };
        let id = obj.get("id").and_then(|v| v.as_u64()).unwrap_or((i + 1) as u64);
        let name = obj.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
        let ctx = if name.is_empty() {
            format!("Evento común #{}", id)
        } else {
            format!("Evento común · {} (#{})", name, id)
        };
        if !name.is_empty() {
            push_occ(
                occ,
                rel,
                format!("/{}/name", i),
                name,
                "database",
                "Evento común",
                &format!("Nombre #{}", id),
            );
        }
        if let Some(list) = obj.get("list").and_then(|v| v.as_array()) {
            extract_commands(list, &format!("/{}/list", i), &ctx, rel, occ);
        }
    }
}

fn extract_troops(json: &Value, rel: &str, occ: &mut Vec<TextOccurrence>) {
    let Some(arr) = json.as_array() else { return };
    for (ti, item) in arr.iter().enumerate() {
        let Some(obj) = item.as_object() else { continue };
        let id = obj.get("id").and_then(|v| v.as_u64()).unwrap_or((ti + 1) as u64);
        let name = obj.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
        let ctx = if name.is_empty() {
            format!("Tropa #{}", id)
        } else {
            format!("Tropa · {} (#{})", name, id)
        };
        let Some(pages) = obj.get("pages").and_then(|v| v.as_array()) else {
            continue;
        };
        for (pi, page) in pages.iter().enumerate() {
            if let Some(list) = page.get("list").and_then(|v| v.as_array()) {
                extract_commands(list, &format!("/{}/pages/{}/list", ti, pi), &ctx, rel, occ);
            }
        }
    }
}

/// Extrae los textos de una lista de comandos de evento (códigos MV/MZ)
fn extract_commands(
    list: &[Value],
    base_ptr: &str,
    ctx: &str,
    rel: &str,
    occ: &mut Vec<TextOccurrence>,
) {
    let mut speaker = String::new();
    for (ci, cmd) in list.iter().enumerate() {
        let Some(code) = cmd.get("code").and_then(|v| v.as_i64()) else {
            continue;
        };
        let Some(params) = cmd.get("parameters").and_then(|v| v.as_array()) else {
            continue;
        };
        let cptr = format!("{}/{}", base_ptr, ci);
        let p = |idx: usize, suffix: String| format!("{}/parameters/{}{}", cptr, idx, suffix);

        match code {
            // Show Text: nombre del hablante (MZ, params[4])
            101 => {
                speaker = params
                    .get(4)
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if !speaker.is_empty() {
                    push_occ(occ, rel, p(4, String::new()), &speaker, "speaker", ctx, "Nombre del hablante");
                }
            }
            // Show Text line / Show Scrolling Text line
            401 | 405 => {
                if let Some(t) = params.first().and_then(|v| v.as_str()) {
                    let extra = if speaker.is_empty() {
                        String::new()
                    } else {
                        format!("Habla: {}", speaker)
                    };
                    push_occ(occ, rel, p(0, String::new()), t, "dialogue", ctx, &extra);
                }
            }
            // Show Choices: params[0] = [choice, choice, ...]
            102 => {
                if let Some(arr) = params.first().and_then(|v| v.as_array()) {
                    for (oi, o) in arr.iter().enumerate() {
                        if let Some(t) = o.as_str() {
                            push_occ(
                                occ,
                                rel,
                                p(0, format!("/{}", oi)),
                                t,
                                "choice",
                                ctx,
                                "Opción",
                            );
                        }
                    }
                }
            }
            // When [choice]: params[1] = texto de la opción
            402 => {
                if let Some(t) = params.get(1).and_then(|v| v.as_str()) {
                    if !t.trim().is_empty() && t.trim() != "Else" {
                        push_occ(occ, rel, p(1, String::new()), t, "choice", ctx, "Opción");
                    }
                }
            }
            // Change Name / Nickname / Profile
            320 | 324 | 325 => {
                if let Some(t) = params.get(1).and_then(|v| v.as_str()) {
                    push_occ(occ, rel, p(1, String::new()), t, "dialogue", ctx, "Nombre");
                }
            }
            _ => {}
        }
    }
}

// ── Agrupación y vista ───────────────────────────────────

/// Agrupa ocurrencias por texto original (una traducción sirve para todas)
pub fn build_entries(
    occurrences: &[TextOccurrence],
    translations: &BTreeMap<String, String>,
) -> Vec<TextEntry> {
    let mut order: Vec<String> = Vec::new();
    let mut map: HashMap<String, TextEntry> = HashMap::new();

    for o in occurrences {
        if o.original.trim().is_empty() {
            continue;
        }
        let entry = map.entry(o.original.clone()).or_insert_with(|| {
            order.push(o.original.clone());
            TextEntry {
                original: o.original.clone(),
                translation: translations.get(&o.original).cloned().unwrap_or_default(),
                count: 0,
                kind: o.kind.to_string(),
                contexts: Vec::new(),
            }
        });
        entry.count += 1;
        if entry.contexts.len() < 3 && !entry.contexts.contains(&o.context) {
            entry.contexts.push(o.context.clone());
        }
    }

    order
        .into_iter()
        .filter_map(|k| map.remove(&k))
        .collect()
}

/// Construye la vista completa para un juego
pub fn view_for(translations_dir: &Path, game_name: &str, game_root: &Path) -> TranslationView {
    let tf = load_translation(translations_dir, game_name);
    let occurrences = extract_occurrences(game_root);

    if occurrences.is_empty() {
        return TranslationView {
            supported: false,
            entries: Vec::new(),
            total: 0,
            translated: 0,
            target_lang: tf.target_lang,
            has_translation: !tf.entries.is_empty(),
            message: Some(
                "No se encontraron textos JSON de RPG Maker MV/MZ en este juego.".to_string(),
            ),
        };
    }

    let entries = build_entries(&occurrences, &tf.entries);
    let total = entries.len();
    let translated = entries
        .iter()
        .filter(|e| !e.translation.trim().is_empty())
        .count();

    TranslationView {
        supported: true,
        entries,
        total,
        translated,
        target_lang: tf.target_lang,
        has_translation: !tf.entries.is_empty(),
        message: None,
    }
}

// ── Aplicación (overlay para el GameServer) ──────────────

fn set_pointer_string(json: &mut Value, pointer: &str, value: &str) -> bool {
    let tokens: Vec<&str> = pointer.trim_start_matches('/').split('/').collect();
    if tokens.is_empty() {
        return false;
    }
    let mut cur = json;
    for (i, token) in tokens.iter().enumerate() {
        let last = i + 1 == tokens.len();
        match cur {
            Value::Object(map) => {
                let key = unesc(token);
                if last {
                    if let Some(slot) = map.get_mut(&key) {
                        if slot.is_string() {
                            *slot = Value::String(value.to_string());
                            return true;
                        }
                    }
                    return false;
                }
                match map.get_mut(&key) {
                    Some(v) => cur = v,
                    None => return false,
                }
            }
            Value::Array(arr) => {
                let Ok(idx) = token.parse::<usize>() else {
                    return false;
                };
                if last {
                    if let Some(slot) = arr.get_mut(idx) {
                        if slot.is_string() {
                            *slot = Value::String(value.to_string());
                            return true;
                        }
                    }
                    return false;
                }
                match arr.get_mut(idx) {
                    Some(v) => cur = v,
                    None => return false,
                }
            }
            _ => return false,
        }
    }
    false
}

/// Genera archivos JSON parcheados (ruta relativa -> bytes) para los
/// textos que tengan traducción. El GameServer los sirve en lugar del
/// archivo original sin tocar el disco del juego.
pub fn build_overlay(
    game_root: &Path,
    translations: &BTreeMap<String, String>,
) -> HashMap<String, Vec<u8>> {
    let mut overlay: HashMap<String, Vec<u8>> = HashMap::new();
    if translations.is_empty() {
        return overlay;
    }

    let occurrences = extract_occurrences(game_root);
    let mut by_file: HashMap<String, Vec<&TextOccurrence>> = HashMap::new();
    for o in &occurrences {
        let has = translations
            .get(&o.original)
            .map(|t| !t.trim().is_empty())
            .unwrap_or(false);
        if has {
            by_file.entry(o.file.clone()).or_default().push(o);
        }
    }

    for (rel, items) in by_file {
        let path = game_root.join(&rel);
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(mut json) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let mut changed = false;
        for o in items {
            if let Some(tr) = translations.get(&o.original) {
                if set_pointer_string(&mut json, &o.pointer, tr) {
                    changed = true;
                }
            }
        }
        if changed {
            if let Ok(bytes) = serde_json::to_vec(&json) {
                overlay.insert(rel, bytes);
            }
        }
    }

    overlay
}

// ── Exportar / importar (manual) ─────────────────────────

fn csv_field(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

/// Exporta a CSV con cabecera (original, traducción). Incluye BOM UTF-8
/// para que las hojas de cálculo reconozcan los acentos.
pub fn to_csv(entries: &[TextEntry]) -> String {
    let mut out = String::from("\u{feff}original,traduccion\n");
    for e in entries {
        out.push_str(&csv_field(&e.original));
        out.push(',');
        out.push_str(&csv_field(&e.translation));
        out.push('\n');
    }
    out
}

/// Parser CSV mínimo para dos columnas (soporta comillas y saltos de línea)
pub fn parse_csv(content: &str) -> Vec<(String, String)> {
    let content = content.trim_start_matches('\u{feff}');
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = content.chars().peekable();

    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(c);
            }
        } else {
            match c {
                '"' => in_quotes = true,
                ',' => {
                    row.push(std::mem::take(&mut field));
                }
                '\r' => {}
                '\n' => {
                    row.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut row));
                }
                _ => field.push(c),
            }
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }

    let mut out = Vec::new();
    for (idx, cols) in rows.into_iter().enumerate() {
        if idx == 0 && cols.first().map(|s| s.trim().eq_ignore_ascii_case("original")).unwrap_or(false) {
            continue;
        }
        if let (Some(orig), Some(tr)) = (cols.first(), cols.get(1)) {
            if !orig.trim().is_empty() {
                out.push((orig.clone(), tr.clone()));
            }
        }
    }
    out
}

/// Importa JSON (formato exportado, mapa plano o lista de entradas)
pub fn parse_import_json(content: &str) -> Result<BTreeMap<String, String>, String> {
    let trimmed = content.trim_start_matches('\u{feff}').trim();
    let v: Value = serde_json::from_str(trimmed).map_err(|e| format!("JSON inválido: {}", e))?;
    let mut out = BTreeMap::new();

    if let Some(entries) = v.get("entries") {
        if let Some(obj) = entries.as_object() {
            for (k, val) in obj {
                if let Some(s) = val.as_str() {
                    if !s.trim().is_empty() {
                        out.insert(k.clone(), s.to_string());
                    }
                }
            }
            return Ok(out);
        }
        if let Some(arr) = entries.as_array() {
            for it in arr {
                let o = it.get("original").and_then(|x| x.as_str());
                let t = it
                    .get("translation")
                    .or_else(|| it.get("traduccion"))
                    .and_then(|x| x.as_str());
                if let (Some(o), Some(t)) = (o, t) {
                    if !t.trim().is_empty() {
                        out.insert(o.to_string(), t.to_string());
                    }
                }
            }
            return Ok(out);
        }
    }

    if let Some(obj) = v.as_object() {
        for (k, val) in obj {
            if let Some(s) = val.as_str() {
                if !s.trim().is_empty() {
                    out.insert(k.clone(), s.to_string());
                }
            }
        }
        return Ok(out);
    }

    Err("Formato JSON no reconocido. Usa el archivo exportado por el lanzador.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn sample_game() -> tempfile::TempDir {
        let dir = tempdir().unwrap();
        let data = dir.path().join("data");
        std::fs::create_dir_all(&data).unwrap();

        std::fs::write(
            data.join("System.json"),
            r#"{"gameTitle":"Hero Quest","terms":{"messages":{"victory":"%1 was victorious!","alwaysDash":"Always Dash"},"basic":["Level","HP"],"commands":["Fight","Escape"],"params":["Max HP","Attack"]}}"#,
        )
        .unwrap();

        std::fs::write(data.join("MapInfos.json"), r#"[null,{"id":1,"name":"Village"}]"#).unwrap();

        std::fs::write(
            data.join("Items.json"),
            r#"[null,{"id":1,"name":"Potion","description":"Restores 50 HP."}]"#,
        )
        .unwrap();

        std::fs::write(
            data.join("Map001.json"),
            r#"{"displayName":"Start","events":[null,{"id":1,"name":"NPC","pages":[{"list":[
                {"code":101,"indent":0,"parameters":["Face",0,0,2,"Elder"]},
                {"code":101,"indent":0,"parameters":["",0,0,2,"Old Man"]},
                {"code":401,"indent":0,"parameters":["Hello, hero!"]},
                {"code":401,"indent":0,"parameters":[""]},
                {"code":102,"indent":0,"parameters":[["Yes","No"],1,0]},
                {"code":402,"indent":0,"parameters":[0,"Yes"]},
                {"code":402,"indent":0,"parameters":[1,"Else"]},
                {"code":355,"indent":0,"parameters":["console.log('x')"]}
            ]}]}]}"#,
        )
        .unwrap();
        dir
    }

    #[test]
    fn test_extract_and_group() {
        let dir = sample_game();
        let occ = extract_occurrences(dir.path());
        let entries = build_entries(&occ, &BTreeMap::new());

        let originals: Vec<&str> = entries.iter().map(|e| e.original.as_str()).collect();
        assert!(originals.contains(&"Hero Quest"));
        assert!(originals.contains(&"%1 was victorious!"));
        assert!(originals.contains(&"Village"));
        assert!(originals.contains(&"Potion"));
        assert!(originals.contains(&"Restores 50 HP."));
        assert!(originals.contains(&"Hello, hero!"));
        assert!(originals.contains(&"Yes"));
        assert!(originals.contains(&"Elder"));
        assert!(originals.contains(&"Old Man"));
        assert!(!originals.contains(&"Else"));
        assert!(!originals.contains(&""));
        // "Yes" aparece en 102 (opción) y en 402 (cuando)
        let yes = entries.iter().find(|e| e.original == "Yes").unwrap();
        assert_eq!(yes.count, 2);
        // Los saltos de línea vacíos no generan entradas
        assert!(entries.iter().all(|e| !e.original.is_empty()));
    }

    #[test]
    fn test_overlay_patches_only_translated() {
        let dir = sample_game();
        let mut tr = BTreeMap::new();
        tr.insert("Hello, hero!".to_string(), "¡Hola, héroe!".to_string());
        tr.insert("Potion".to_string(), "Poción".to_string());
        tr.insert("Village".to_string(), "Aldea".to_string());

        let overlay = build_overlay(dir.path(), &tr);
        assert!(overlay.contains_key("data/Map001.json"));
        assert!(overlay.contains_key("data/Items.json"));
        assert!(overlay.contains_key("data/MapInfos.json"));
        assert!(!overlay.contains_key("data/System.json"));

        let map: Value = serde_json::from_slice(&overlay["data/Map001.json"]).unwrap();
        let list = map["events"][1]["pages"][0]["list"].as_array().unwrap();
        assert_eq!(list[2]["parameters"][0], "¡Hola, héroe!");
        assert_eq!(list[3]["parameters"][0], "", "los textos sin traducir no cambian");
        assert_eq!(list[5]["parameters"][1], "Yes", "las opciones sin traducir no cambian");

        let items: Value = serde_json::from_slice(&overlay["data/Items.json"]).unwrap();
        assert_eq!(items[1]["name"], "Poción");
        assert_eq!(items[1]["description"], "Restores 50 HP.");

        // El archivo original no se modificó
        let original: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.path().join("data/Map001.json")).unwrap()).unwrap();
        assert_eq!(original["events"][1]["pages"][0]["list"][2]["parameters"][0], "Hello, hero!");
    }

    #[test]
    fn test_overlay_with_terms_and_choices() {
        let dir = sample_game();
        let mut tr = BTreeMap::new();
        tr.insert("Fight".to_string(), "Luchar".to_string());
        tr.insert("Yes".to_string(), "Sí".to_string());
        tr.insert("Village".to_string(), "Aldea".to_string());

        let overlay = build_overlay(dir.path(), &tr);
        let sys: Value = serde_json::from_slice(&overlay["data/System.json"]).unwrap();
        assert_eq!(sys["terms"]["commands"][0], "Luchar");
        assert_eq!(sys["terms"]["commands"][1], "Escape");
        assert_eq!(sys["gameTitle"], "Hero Quest");

        let map: Value = serde_json::from_slice(&overlay["data/Map001.json"]).unwrap();
        let list = map["events"][1]["pages"][0]["list"].as_array().unwrap();
        assert_eq!(list[4]["parameters"][0][0], "Sí");
        assert_eq!(list[4]["parameters"][0][1], "No");
        assert_eq!(list[5]["parameters"][1], "Sí");
    }

    #[test]
    fn test_glossary_and_memory() {
        let dir = tempfile::tempdir().unwrap();
        let mut g = BTreeMap::new();
        g.insert(" Guild ".to_string(), " Gremio ".to_string());
        g.insert("Vacío".to_string(), "  ".to_string());
        assert_eq!(save_glossary(dir.path(), &g).unwrap(), 1);
        let loaded = load_glossary(dir.path());
        assert_eq!(loaded.get("Guild").map(|s| s.as_str()), Some("Gremio"));
        assert_eq!(loaded.len(), 1);

        let mut tf = TranslationFile::default();
        tf.target_lang = "es".to_string();
        tf.entries.insert("Potion".to_string(), "Poción".to_string());
        save_translation(dir.path(), "otro", &tf).unwrap();
        let mem = collect_memory(dir.path(), "mio", "es");
        assert_eq!(mem.get("Potion").map(|s| s.as_str()), Some("Poción"));
        assert!(collect_memory(dir.path(), "mio", "en").is_empty());
        assert!(collect_memory(dir.path(), "otro", "es").is_empty());
    }

    #[test]
    fn test_translation_file_roundtrip() {
        let dir = tempdir().unwrap();
        let mut tf = TranslationFile::default();
        tf.target_lang = "es".to_string();
        tf.entries.insert("Hello".into(), "Hola".into());
        tf.entries.insert("Empty".into(), "   ".into());

        let saved = save_translation(dir.path(), "My Game (v1)", &tf).unwrap();
        assert!(!saved.entries.contains_key("Empty"));
        let loaded = load_translation(dir.path(), "My Game (v1)");
        assert_eq!(loaded.entries.get("Hello").map(|s| s.as_str()), Some("Hola"));
        assert_eq!(loaded.target_lang, "es");
        assert!(translation_path(dir.path(), "My Game (v1)").exists());
    }

    #[test]
    fn test_csv_roundtrip() {
        let entries = vec![
            TextEntry {
                original: "Hello, \"world\"".into(),
                translation: "Hola, \"mundo\"\nadiós".into(),
                count: 1,
                kind: "dialogue".into(),
                contexts: vec![],
            },
            TextEntry {
                original: "Line 2".into(),
                translation: "Línea 2".into(),
                count: 1,
                kind: "dialogue".into(),
                contexts: vec![],
            },
        ];
        let csv = to_csv(&entries);
        let parsed = parse_csv(&csv);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].0, "Hello, \"world\"");
        assert_eq!(parsed[0].1, "Hola, \"mundo\"\nadiós");
        assert_eq!(parsed[1].0, "Line 2");
        assert_eq!(parsed[1].1, "Línea 2");
    }

    #[test]
    fn test_parse_import_json_variants() {
        let exported = r#"{"version":1,"game":"g","entries":{"Hello":"Hola","Empty":"  "}}"#;
        let map = parse_import_json(exported).unwrap();
        assert_eq!(map.len(), 1);
        assert_eq!(map.get("Hello").map(|s| s.as_str()), Some("Hola"));

        let list = r#"{"entries":[{"original":"Yes","translation":"Sí"},{"original":"No","traduccion":""}]}"#;
        let map = parse_import_json(list).unwrap();
        assert_eq!(map.get("Yes").map(|s| s.as_str()), Some("Sí"));
        assert!(!map.contains_key("No"));

        let plain = r#"{"Potion":"Poción"}"#;
        let map = parse_import_json(plain).unwrap();
        assert_eq!(map.get("Potion").map(|s| s.as_str()), Some("Poción"));

        assert!(parse_import_json("no es json").is_err());
    }

    #[test]
    fn test_view_unsupported_game() {
        let dir = tempdir().unwrap();
        let view = view_for(dir.path(), "g", dir.path());
        assert!(!view.supported);
        assert!(view.entries.is_empty());
    }

    #[test]
    fn test_view_reports_progress() {
        let dir = sample_game();
        let tdir = tempdir().unwrap();
        let mut tf = TranslationFile::default();
        tf.entries.insert("Potion".into(), "Poción".into());
        save_translation(tdir.path(), "g", &tf).unwrap();
        let view = view_for(tdir.path(), "g", dir.path());
        assert!(view.supported);
        assert_eq!(view.translated, 1);
        assert!(view.total > 10);
    }
}
