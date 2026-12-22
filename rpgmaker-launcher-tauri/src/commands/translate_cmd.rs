// ============================================================
//  RPG Maker Launcher - Translation Commands
// ============================================================
// Comandos IPC para extraer, editar, exportar/importar y
// traducir con IA los textos de juegos RPG Maker MV/MZ.
// ============================================================

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use tauri::{command, Emitter};

use crate::core::state::AppState;
use crate::engine::ai_translate;
use crate::engine::translator::{self, TranslationView};

fn translations_dir(state: &AppState) -> PathBuf {
    state.data_dir.join(translator::TRANSLATIONS_DIR)
}

/// Reconstruye overlay y pares y los envía al juego activo si coincide.
/// Así los cambios se aplican sin reiniciar el juego.
async fn refresh_live_translation(
    state: &AppState,
    game_name: &str,
    game_path: &str,
    entries: &BTreeMap<String, String>,
) {
    let session = state.get_session().await;
    if session.game_name.as_deref() != Some(game_name) {
        return;
    }
    let root = PathBuf::from(game_path);
    let pairs: Vec<(String, String)> = entries
        .iter()
        .filter(|(_, t)| !t.trim().is_empty())
        .map(|(o, t)| (o.clone(), t.clone()))
        .collect();
    let entries_for_overlay = entries.clone();
    let overlay = tokio::task::spawn_blocking(move || {
        translator::build_overlay(&root, &entries_for_overlay)
    })
    .await
    .unwrap_or_default();
    state.live_translation.set(overlay, pairs).await;
    log::info!("Traducción en vivo actualizada para '{}'", game_name);
}

/// Resultado simple al guardar/limpiar traducciones
#[derive(serde::Serialize)]
pub struct SaveTranslationResult {
    pub ok: bool,
    pub translated: usize,
}

/// Resultado de la traducción automática
#[derive(serde::Serialize)]
pub struct AutoTranslateResult {
    pub translated: usize,
    pub reused: usize,
    pub failed: usize,
    pub batches: usize,
    pub errors: Vec<String>,
}

/// Obtiene el glosario global (término original -> traducción preferida)
#[command]
pub async fn get_glossary(
    state: tauri::State<'_, AppState>,
) -> Result<BTreeMap<String, String>, String> {
    Ok(translator::load_glossary(&translations_dir(&state)))
}

/// Guarda el glosario global y devuelve cuántos términos quedaron
#[command]
pub async fn save_glossary(
    entries: BTreeMap<String, String>,
    state: tauri::State<'_, AppState>,
) -> Result<usize, String> {
    translator::save_glossary(&translations_dir(&state), &entries)
}

/// Obtiene los textos del juego y las traducciones guardadas
#[command]
pub async fn get_translation(
    game_name: String,
    game_path: String,
    state: tauri::State<'_, AppState>,
) -> Result<TranslationView, String> {
    let tdir = translations_dir(&state);
    let root = PathBuf::from(game_path);
    tokio::task::spawn_blocking(move || translator::view_for(&tdir, &game_name, &root))
        .await
        .map_err(|e| format!("Error extrayendo textos: {}", e))
}

/// Guarda el mapa original -> traducción para un juego
#[command]
pub async fn save_translation(
    game_name: String,
    game_path: Option<String>,
    entries: BTreeMap<String, String>,
    target_lang: Option<String>,
    state: tauri::State<'_, AppState>,
) -> Result<SaveTranslationResult, String> {
    let tdir = translations_dir(&state);
    let mut tf = translator::load_translation(&tdir, &game_name);
    if let Some(lang) = target_lang {
        let lang = lang.trim();
        if !lang.is_empty() {
            tf.target_lang = lang.to_string();
        }
    }
    tf.entries = entries
        .into_iter()
        .filter(|(k, v)| !k.trim().is_empty() && !v.trim().is_empty())
        .collect();

    let saved = translator::save_translation(&tdir, &game_name, &tf)?;
    let translated = saved.entries.len();
    if let Some(gp) = game_path {
        refresh_live_translation(state.inner(), &game_name, &gp, &tf.entries).await;
    }
    Ok(SaveTranslationResult {
        ok: true,
        translated,
    })
}

/// Borra todas las traducciones guardadas de un juego
#[command]
pub async fn clear_translation(
    game_name: String,
    game_path: Option<String>,
    state: tauri::State<'_, AppState>,
) -> Result<SaveTranslationResult, String> {
    let tdir = translations_dir(&state);
    let path = translator::translation_path(&tdir, &game_name);
    if path.exists() {
        std::fs::remove_file(&path).map_err(|e| format!("No se pudo borrar: {}", e))?;
    }
    if let Some(gp) = game_path {
        refresh_live_translation(state.inner(), &game_name, &gp, &BTreeMap::new()).await;
    }
    Ok(SaveTranslationResult {
        ok: true,
        translated: 0,
    })
}

/// Exporta los textos a CSV (manual, con todas las filas) o JSON
#[command]
pub async fn export_translation(
    game_name: String,
    game_path: String,
    path: String,
    state: tauri::State<'_, AppState>,
) -> Result<String, String> {
    let tdir = translations_dir(&state);
    let root = PathBuf::from(game_path);
    let name = game_name.clone();
    let tdir_view = tdir.clone();
    let view = tokio::task::spawn_blocking(move || translator::view_for(&tdir_view, &name, &root))
        .await
        .map_err(|e| format!("Error extrayendo textos: {}", e))?;

    if !view.supported {
        return Err(view
            .message
            .unwrap_or_else(|| "Juego sin textos MV/MZ".to_string()));
    }

    let lower = path.to_ascii_lowercase();
    let content = if lower.ends_with(".csv") {
        translator::to_csv(&view.entries)
    } else if lower.ends_with(".json") {
        let mut tf = translator::load_translation(&tdir, &game_name);
        tf.entries = view
            .entries
            .iter()
            .filter(|e| !e.translation.trim().is_empty())
            .map(|e| (e.original.clone(), e.translation.clone()))
            .collect();
        serde_json::to_string_pretty(&tf).map_err(|e| e.to_string())?
    } else {
        return Err("Usa un archivo con extensión .csv o .json".to_string());
    };

    std::fs::write(&path, content).map_err(|e| format!("No se pudo escribir {}: {}", path, e))?;
    Ok(path)
}

/// Importa traducciones desde CSV o JSON y devuelve la vista actualizada
#[command]
pub async fn import_translation(
    game_name: String,
    game_path: String,
    path: String,
    state: tauri::State<'_, AppState>,
) -> Result<TranslationView, String> {
    let file_text =
        std::fs::read_to_string(&path).map_err(|e| format!("No se pudo leer {}: {}", path, e))?;
    let lower = path.to_ascii_lowercase();
    let imported: BTreeMap<String, String> = if lower.ends_with(".csv") {
        translator::parse_csv(&file_text)
            .into_iter()
            .filter(|(_, t)| !t.trim().is_empty())
            .collect()
    } else {
        translator::parse_import_json(&file_text)?
    };

    if imported.is_empty() {
        return Err("El archivo no contiene traducciones".to_string());
    }

    let tdir = translations_dir(&state);
    let mut tf = translator::load_translation(&tdir, &game_name);
    for (original, translation) in imported {
        if !translation.trim().is_empty() {
            tf.entries.insert(original, translation);
        }
    }
    translator::save_translation(&tdir, &game_name, &tf)?;
    refresh_live_translation(state.inner(), &game_name, &game_path, &tf.entries).await;

    let root = PathBuf::from(game_path);
    tokio::task::spawn_blocking(move || translator::view_for(&tdir, &game_name, &root))
        .await
        .map_err(|e| format!("Error extrayendo textos: {}", e))
}

/// Traduce con IA los textos originales indicados (solo los pendientes)
#[command]
pub async fn auto_translate(
    game_name: String,
    game_path: Option<String>,
    originals: Vec<String>,
    target_lang: String,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<AutoTranslateResult, String> {
    let tdir = translations_dir(&state);
    let mut tf = translator::load_translation(&tdir, &game_name);
    let lang = if target_lang.trim().is_empty() {
        if tf.target_lang.trim().is_empty() {
            "es".to_string()
        } else {
            tf.target_lang.clone()
        }
    } else {
        target_lang.trim().to_string()
    };
    tf.target_lang = lang.clone();

    // Deduplicar y filtrar los que ya tienen traducción
    let mut seen = HashSet::new();
    let pending: Vec<String> = originals
        .into_iter()
        .filter(|o| !o.trim().is_empty())
        .filter(|o| seen.insert(o.clone()))
        .filter(|o| {
            tf.entries
                .get(o)
                .map(|t| t.trim().is_empty())
                .unwrap_or(true)
        })
        .collect();

    if pending.is_empty() {
        return Ok(AutoTranslateResult {
            translated: 0,
            reused: 0,
            failed: 0,
            batches: 0,
            errors: Vec::new(),
        });
    }

    // Memoria de traducción: reutilizar textos ya traducidos en otros juegos
    // al mismo idioma antes de llamar a la IA.
    let memory = translator::collect_memory(&tdir, &game_name, &lang);
    let mut reused = 0usize;
    let mut to_translate: Vec<String> = Vec::new();
    for original in pending {
        if let Some(done) = memory.get(&original) {
            tf.entries.insert(original, done.clone());
            reused += 1;
        } else {
            to_translate.push(original);
        }
    }
    if reused > 0 {
        translator::save_translation(&tdir, &game_name, &tf)?;
        if let Some(gp) = game_path.as_deref() {
            refresh_live_translation(state.inner(), &game_name, gp, &tf.entries).await;
        }
    }
    let pending = to_translate;
    if pending.is_empty() {
        return Ok(AutoTranslateResult {
            translated: 0,
            reused,
            failed: 0,
            batches: 0,
            errors: Vec::new(),
        });
    }

    let glossary: Vec<(String, String)> = translator::load_glossary(&tdir)
        .into_iter()
        .filter(|(k, v)| !k.trim().is_empty() && !v.trim().is_empty())
        .collect();
    let ai_cfg = state
        .config
        .get()
        .await
        .ai
        .unwrap_or_else(Default::default);
    let client = ai_translate::build_client()?;
    let total = pending.len();
    let total_batches = (total + ai_translate::BATCH_SIZE - 1) / ai_translate::BATCH_SIZE;
    let mut translated = 0usize;
    let mut failed = 0usize;
    let mut errors: Vec<String> = Vec::new();

    for (bi, chunk) in pending.chunks(ai_translate::BATCH_SIZE).enumerate() {
        let _ = app.emit(
            "translation_progress",
            serde_json::json!({
                "game": game_name,
                "batch": bi + 1,
                "batches": total_batches,
                "translated": translated,
                "total": total,
            }),
        );

        match ai_translate::translate_batch(
            &client,
            &ai_cfg.base_url,
            &ai_cfg.api_key,
            &ai_cfg.model,
            chunk,
            &lang,
            &glossary,
        )
        .await
        {
            Ok(map) => {
                for (idx, tr) in map {
                    if idx < chunk.len() && !tr.trim().is_empty() {
                        tf.entries.insert(chunk[idx].clone(), tr);
                        translated += 1;
                    }
                }
                // Guardar tras cada lote para no perder progreso
                translator::save_translation(&tdir, &game_name, &tf)?;
                if let Some(gp) = game_path.as_deref() {
                    refresh_live_translation(state.inner(), &game_name, gp, &tf.entries).await;
                }
            }
            Err(e) => {
                failed += chunk.len();
                errors.push(format!("Lote {}: {}", bi + 1, e));
                // Si falla el primer lote es un error de configuración/red:
                // abortar sin seguir golpeando la API.
                if bi == 0 {
                    return Err(e);
                }
                // Guardar lo ya traducido antes de abortar
                let _ = translator::save_translation(&tdir, &game_name, &tf);
                break;
            }
        }
    }

    let _ = app.emit(
        "translation_progress",
        serde_json::json!({
            "game": game_name,
            "batch": total_batches,
            "batches": total_batches,
            "translated": translated,
            "total": total,
            "done": true,
        }),
    );

    if translated > 0 || failed == 0 {
        translator::save_translation(&tdir, &game_name, &tf)?;
        if let Some(gp) = game_path.as_deref() {
            refresh_live_translation(state.inner(), &game_name, gp, &tf.entries).await;
        }
    }

    Ok(AutoTranslateResult {
        translated,
        reused,
        failed,
        batches: total_batches,
        errors,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_save_translation_filters_empty() {
        // Prueba de la lógica de filtrado sin Tauri State
        let dir = tempfile::tempdir().unwrap();
        let mut tf = translator::TranslationFile::default();
        tf.entries.insert("A".into(), "Uno".into());
        tf.entries.insert("B".into(), "".into());
        let saved = translator::save_translation(dir.path(), "juego", &tf).unwrap();
        assert_eq!(saved.entries.len(), 1);
        assert_eq!(saved.entries.get("A").map(|s| s.as_str()), Some("Uno"));
    }
}
