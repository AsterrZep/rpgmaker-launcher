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
    pub failed: usize,
    pub batches: usize,
    pub errors: Vec<String>,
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
    Ok(SaveTranslationResult {
        ok: true,
        translated: saved.entries.len(),
    })
}

/// Borra todas las traducciones guardadas de un juego
#[command]
pub async fn clear_translation(
    game_name: String,
    state: tauri::State<'_, AppState>,
) -> Result<SaveTranslationResult, String> {
    let tdir = translations_dir(&state);
    let path = translator::translation_path(&tdir, &game_name);
    if path.exists() {
        std::fs::remove_file(&path).map_err(|e| format!("No se pudo borrar: {}", e))?;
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

    let root = PathBuf::from(game_path);
    tokio::task::spawn_blocking(move || translator::view_for(&tdir, &game_name, &root))
        .await
        .map_err(|e| format!("Error extrayendo textos: {}", e))
}

/// Traduce con IA los textos originales indicados (solo los pendientes)
#[command]
pub async fn auto_translate(
    game_name: String,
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
            failed: 0,
            batches: 0,
            errors: Vec::new(),
        });
    }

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
    }

    Ok(AutoTranslateResult {
        translated,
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
