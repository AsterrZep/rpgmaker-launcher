// ============================================================
//  RPG Maker Launcher - Sync Commands
// ============================================================
// Comandos IPC para sincronización de partidas guardadas.
// ============================================================

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{command, Emitter};

use crate::core::config::ConfigManager;
use crate::core::state::AppState;
use crate::services::sync::{is_native_save_file, is_native_save_name};
use crate::services::webdav::{self, WebDavClient};

/// Estado de sincronización de un juego
#[derive(serde::Serialize)]
pub struct SyncStatus {
    pub destination: String,
    pub auto_sync: bool,
    pub games: Vec<GameSyncStatus>,
}

/// Estado de sincronización de un juego individual
#[derive(serde::Serialize)]
pub struct GameSyncStatus {
    pub name: String,
    pub local_saves: i32,
    pub dest_saves: i32,
}

/// Resultado de sincronización
#[derive(serde::Serialize)]
pub struct SyncResult {
    pub ok: bool,
    pub mode: String,
    pub results: Vec<GameSyncResult>,
}

/// Resultado de sincronización de un juego
#[derive(serde::Serialize)]
pub struct GameSyncResult {
    pub game: String,
    pub count: usize,
}

/// Obtiene el estado de sincronización
///
/// # Returns
/// Estado actual de sincronización
#[command]
pub async fn get_sync_status(
    state: tauri::State<'_, AppState>,
) -> Result<SyncStatus, String> {
    let (dest_folder, auto_sync) = state.config.get_sync_settings().await;
    let games = state.scan_games().await.map_err(|e| e.to_string())?;

    let mut game_statuses = Vec::new();

    for game in &games {
        let local_save_dir = game.path.join("save");
        let local_count = if local_save_dir.is_dir() {
            count_saves(&local_save_dir)
        } else {
            count_native_saves(&game.path)
        };

        let dest_save_dir = if !dest_folder.is_empty() {
            PathBuf::from(&dest_folder).join(&game.name).join("save")
        } else {
            PathBuf::new()
        };

        let dest_count = if !dest_folder.is_empty() {
            count_saves(&dest_save_dir)
        } else {
            -1
        };

        game_statuses.push(GameSyncStatus {
            name: game.name.clone(),
            local_saves: local_count,
            dest_saves: dest_count,
        });
    }

    Ok(SyncStatus {
        destination: dest_folder,
        auto_sync,
        games: game_statuses,
    })
}

/// Ejecuta sincronización (push o pull)
///
/// # Arguments
/// * `mode` - "push" o "pull"
/// * `folder` - Carpeta destino (opcional)
/// * `state` - Estado de la aplicación
///
/// # Returns
/// Resultado de la sincronización
#[command]
pub async fn execute_sync(
    mode: String,
    folder: Option<String>,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<SyncResult, String> {
    if mode != "push" && mode != "pull" {
        return Err("Modo inválido: usar 'push' o 'pull'".to_string());
    }

    let (dest_folder, _auto) = state.config.get_sync_settings().await;
    let dest_folder = folder.unwrap_or(dest_folder);

    if dest_folder.is_empty() {
        return Err("Carpeta destino no configurada".to_string());
    }

    let dest_path = PathBuf::from(&dest_folder);
    if !dest_path.exists() {
        return Err("La carpeta destino no existe".to_string());
    }

    let games = state.scan_games().await.map_err(|e| e.to_string())?;
    let sync_service = crate::services::sync::SyncService::new(dest_path.clone(), false);
    let mut sync_results = Vec::new();

    for game in &games {
        let save_dir = game.path.join("save");
        let result = if save_dir.is_dir() {
            sync_service.sync_game(&game.name, &save_dir, &mode)
        } else if matches!(game.engine.as_str(), "XP" | "VX" | "VXAce") {
            sync_service.sync_game_with_filter(
                &game.name,
                &game.path,
                &mode,
                Some(is_native_save_file),
            )
        } else {
            continue;
        };
        match result {
            Ok(r) => sync_results.push(r),
            Err(e) => log::error!("Error sincronizando {}: {}", game.name, e),
        }
    }

    let results: Vec<GameSyncResult> = sync_results
        .iter()
        .map(|r| GameSyncResult {
            game: r.game.clone(),
            count: r.count,
        })
        .collect();

    log::info!("Sincronización completada: {} ({})", mode, results.len());

    for r in &results {
        let _ = app.emit(
            "sync_complete",
            serde_json::json!({"game": r.game, "direction": mode}),
        );
    }
    
    Ok(SyncResult {
        ok: true,
        mode,
        results,
    })
}

/// Crea backup de saves de un juego
///
/// # Arguments
/// * `game_name` - Nombre del juego
/// * `game_path` - Ruta al directorio del juego
///
/// # Returns
/// Ruta del backup creado
#[command]
pub async fn backup_saves(
    game_name: String,
    game_path: String,
    _state: tauri::State<'_, AppState>,
) -> Result<String, String> {
    let game_dir = PathBuf::from(&game_path);
    let save_subdir = game_dir.join("save");
    let (saves_dir, native_only) = if save_subdir.is_dir() {
        (save_subdir, false)
    } else {
        (game_dir, true)
    };
    let has_saves = if native_only {
        count_native_saves(&saves_dir) > 0
    } else {
        count_saves(&saves_dir) > 0
    };
    if !has_saves {
        return Err("No hay saves para respaldar".to_string());
    }

    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    let backups_dir = ConfigManager::backups_dir();
    let backup_path = backups_dir
        .join(&game_name)
        .join(format!("snapshot-{}", timestamp));

    if let Err(e) = std::fs::create_dir_all(&backup_path) {
        return Err(format!("Error creando directorio de backup: {}", e));
    }

    // Copiar saves
    for entry in std::fs::read_dir(&saves_dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let src = entry.path();
        if src.is_file() {
            if native_only && !is_native_save_file(&src) {
                continue;
            }
            let dst = backup_path.join(src.file_name().unwrap_or_default());
            if let Err(e) = std::fs::copy(&src, &dst) {
                log::error!("Error copiando {}: {}", src.display(), e);
            }
        }
    }

    let path_str = backup_path.to_string_lossy().to_string();
    log::info!("Backup creado: {}", path_str);
    Ok(path_str)
}

/// Lee la configuración WebDAV guardada (URL, usuario, contraseña).
async fn stored_webdav(state: &AppState) -> (String, String, String) {
    let cfg = state.config.get().await;
    match cfg.sync {
        Some(s) => (
            s.webdav_url.unwrap_or_default().trim().to_string(),
            s.webdav_user.unwrap_or_default().trim().to_string(),
            s.webdav_pass.unwrap_or_default(),
        ),
        None => (String::new(), String::new(), String::new()),
    }
}

/// Prueba la conexión con un servidor WebDAV y las credenciales dadas.
#[command]
pub async fn test_webdav(url: String, user: String, password: String) -> Result<String, String> {
    let client = WebDavClient::new(&url, &user, &password)?;
    client.test().await?;
    Ok("Conexión correcta".to_string())
}

/// Sincroniza las partidas con un servidor WebDAV (push o pull).
/// La estructura remota es `<juego>/save/<archivo>`.
#[command]
pub async fn execute_webdav_sync(
    mode: String,
    url: Option<String>,
    user: Option<String>,
    password: Option<String>,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<SyncResult, String> {
    if mode != "push" && mode != "pull" {
        return Err("Modo inválido: usar 'push' o 'pull'".to_string());
    }
    let (stored_url, stored_user, stored_pass) = stored_webdav(&state).await;
    let url = url.unwrap_or(stored_url);
    let user = user.unwrap_or(stored_user);
    let password = password.unwrap_or(stored_pass);
    if url.trim().is_empty() {
        return Err("URL de WebDAV no configurada".to_string());
    }

    let client = WebDavClient::new(&url, &user, &password)?;
    client
        .test()
        .await
        .map_err(|e| format!("Conexión WebDAV fallida: {}", e))?;

    let games = state.scan_games().await.map_err(|e| e.to_string())?;
    let mut results: Vec<GameSyncResult> = Vec::new();
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    for game in &games {
        let save_subdir = game.path.join("save");
        let (dir, native_only) = if save_subdir.is_dir() {
            (save_subdir, false)
        } else if matches!(game.engine.as_str(), "XP" | "VX" | "VXAce") {
            (game.path.clone(), true)
        } else {
            continue;
        };
        let remote_dir = format!("{}/save", webdav::safe_segment(&game.name));

        let count = if mode == "push" {
            let mut n = 0usize;
            if dir.is_dir() {
                let entries = std::fs::read_dir(&dir)
                    .map_err(|e| format!("No se pudo leer {}: {}", dir.display(), e))?;
                for entry in entries.flatten() {
                    let path = entry.path();
                    if !path.is_file() {
                        continue;
                    }
                    if native_only && !is_native_save_file(&path) {
                        continue;
                    }
                    let name = path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string();
                    let data = std::fs::read(&path)
                        .map_err(|e| format!("No se pudo leer {}: {}", path.display(), e))?;
                    let rel = format!("{}/{}", remote_dir, name);
                    client
                        .put_file(&rel, data)
                        .await
                        .map_err(|e| format!("{}: {}", game.name, e))?;
                    n += 1;
                }
            }
            n
        } else {
            let remote_files: Vec<String> = client
                .list_files(&format!("{}/", remote_dir))
                .await
                .map_err(|e| format!("{}: {}", game.name, e))?
                .into_iter()
                .filter(|name| !name.contains('/') && !name.contains('\\') && name != "..")
                .filter(|name| !native_only || is_native_save_name(name))
                .collect();
            if remote_files.is_empty() {
                continue;
            }

            // Backup de las partidas locales antes de sobrescribir
            let local_files: Vec<PathBuf> = std::fs::read_dir(&dir)
                .map(|entries| {
                    entries
                        .flatten()
                        .map(|e| e.path())
                        .filter(|p| {
                            p.is_file() && (!native_only || is_native_save_file(p))
                        })
                        .collect()
                })
                .unwrap_or_default();
            if !local_files.is_empty() {
                let backup_dir = ConfigManager::backups_dir()
                    .join(webdav::safe_segment(&game.name))
                    .join(format!("webdav-pre-pull-{}", timestamp));
                if std::fs::create_dir_all(&backup_dir).is_ok() {
                    for path in &local_files {
                        if let Some(name) = path.file_name() {
                            let _ = std::fs::copy(path, backup_dir.join(name));
                        }
                    }
                    log::info!("Backup pre-pull WebDAV creado: {:?}", backup_dir);
                }
            }

            std::fs::create_dir_all(&dir)
                .map_err(|e| format!("No se pudo crear {}: {}", dir.display(), e))?;
            let mut n = 0usize;
            for name in remote_files {
                let rel = format!("{}/{}", remote_dir, name);
                if let Some(data) = client
                    .get_file(&rel)
                    .await
                    .map_err(|e| format!("{}: {}", game.name, e))?
                {
                    std::fs::write(dir.join(&name), data)
                        .map_err(|e| format!("No se pudo escribir {}: {}", name, e))?;
                    n += 1;
                }
            }
            n
        };

        if count > 0 {
            results.push(GameSyncResult {
                game: game.name.clone(),
                count,
            });
        }
    }

    log::info!("Sincronización WebDAV completada: {} ({} juegos)", mode, results.len());
    for r in &results {
        let _ = app.emit(
            "sync_complete",
            serde_json::json!({"game": r.game, "direction": mode}),
        );
    }
    Ok(SyncResult {
        ok: true,
        mode,
        results,
    })
}

/// Cuenta partidas nativas (Save*.rxdata/rvdata/rvdata2) en la raíz del juego.
fn count_native_saves(dir: &PathBuf) -> i32 {
    if !dir.exists() {
        return -1;
    }
    std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| is_native_save_file(&e.path()))
                .count() as i32
        })
        .unwrap_or(0)
}

/// Cuenta el número de archivos de save en un directorio
fn count_saves(dir: &PathBuf) -> i32 {
    if !dir.exists() {
        return -1;
    }

    let mut count = 0;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            if entry.path().is_file() {
                count += 1;
            }
        }
    }
    count
}
