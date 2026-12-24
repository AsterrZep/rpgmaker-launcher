// ============================================================
//  RPG Maker Launcher - Game Commands
// ============================================================
// Comandos IPC para lanzamiento y gestión de juegos.
// Utiliza el motor de detección nativo en Rust.
// ============================================================

use std::path::{Path, PathBuf};
use tauri::{command, Emitter, Manager};

use crate::core::models::game::{DetectResult, GameInfo, ScanResult};
use crate::core::ports::game_port::GamePort;
use crate::core::state::AppState;

/// Escanea y retorna la lista de juegos instalados
///
/// # Arguments
/// * `state` - Estado de la aplicación
///
/// # Returns
/// Lista de juegos detectados
#[command]
pub async fn get_games(
    state: tauri::State<'_, AppState>,
) -> Result<ScanResult, String> {
    // Usar AppState::scan_games para enriquecer con favoritos,
    // tiempo jugado y portada guardados en launcher-state.json.
    match state.scan_games().await {
        Ok(games) => {
            let total = games.len();
            Ok(ScanResult { games, total })
        }
        Err(e) => Err(format!("Error al escanear juegos: {}", e)),
    }
}

/// Lanza un juego
///
/// # Arguments
/// * `game_name` - Nombre del juego
/// * `game_path` - Ruta al directorio del juego
/// * `engine` - Motor del juego
/// * `state` - Estado de la aplicación
///
/// # Returns
/// Información del lanzamiento
#[command]
pub async fn launch_game(
    game_name: String,
    game_path: String,
    engine: String,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<LaunchResult, String> {
    let path = PathBuf::from(&game_path);

    if !path.exists() {
        return Err("El directorio del juego no existe".to_string());
    }

    // Cerrar ventana de juego anterior si existe
    if let Some(w) = app.get_webview_window("game") {
        let _ = w.close();
    }

    // Verificar si es un juego web
    let is_web = state.game_detector.is_web_engine(&engine);

    if is_web {
        // Detener servidor anterior si existe
        state.stop_server().await;

        // Lanzar juego web con servidor HTTP Axum nativo
        let port = state.game_detector.stable_port(&game_name);
        
        let mut server = crate::services::game_server::GameServer::new(path.clone(), port);
        // Pasar las teclas configuradas a los scripts inyectados
        let cfg = state.config.get().await;
        let teclas = serde_json::to_value(&cfg.teclas).unwrap_or_else(|_| serde_json::json!({}));
        server.set_config(serde_json::json!({
            "teclas": teclas,
            "general": { "lang": cfg.general.lang.clone().unwrap_or_else(|| "es".to_string()) },
            "game": game_name,
        }));

        // Aplicar traducciones guardadas: overlay en memoria, sin tocar el juego
        let translations_dir = state
            .data_dir
            .join(crate::engine::translator::TRANSLATIONS_DIR);
        let tr_entries = crate::engine::translator::load_entries(&translations_dir, &game_name);
        let pairs: Vec<(String, String)> = tr_entries
            .iter()
            .filter(|(_, t)| !t.trim().is_empty())
            .map(|(o, t)| (o.clone(), t.clone()))
            .collect();
        let overlay = tokio::task::spawn_blocking(move || {
            crate::engine::translator::build_overlay(&path, &tr_entries)
        })
        .await
        .unwrap_or_default();
        state.live_translation.set(overlay, pairs).await;
        server.set_live_translation(state.live_translation.clone());

        match server.start(&game_name).await {
            Ok(actual_port) => {
                log::info!(
                    "Servidor HTTP nativo iniciado para '{}' en puerto {}",
                    game_name,
                    actual_port
                );

                // Conservar la señal de apagado mientras el servidor corre
                state.set_server_stop(server.take_shutdown()).await;
                
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs();
                
                // Guardar referencia al servidor activo
                let active_server = crate::core::models::session::ActiveServer {
                    game_name: game_name.clone(),
                    port: actual_port,
                    start_time: now,
                };
                state.set_server(Some(active_server)).await;
                
                // Actualizar sesión activa
                let session = crate::core::models::session::ActiveSession {
                    game_name: Some(game_name.clone()),
                    port: Some(actual_port),
                    start_time: Some(now),
                    running: true,
                };
                state.set_session(session).await;

                // Abrir el juego en una ventana propia (WebKit)
                let url: tauri::Url = format!("http://127.0.0.1:{}/", actual_port)
                    .parse()
                    .map_err(|e| format!("URL inválida: {}", e))?;
                if let Err(e) = tauri::WebviewWindowBuilder::new(
                    &app,
                    "game",
                    tauri::WebviewUrl::External(url),
                )
                .title(&game_name)
                .inner_size(1024.0, 768.0)
                .build()
                {
                    log::error!("No se pudo abrir ventana del juego: {}", e);
                }

                // Notificar al frontend
                let _ = app.emit(
                    "server_started",
                    serde_json::json!({
                        "game": game_name,
                        "port": actual_port,
                        "webkit": true
                    }),
                );
                let _ = app.emit(
                    "game_launched",
                    serde_json::json!({"game": game_name, "engine": engine}),
                );
                
                Ok(LaunchResult {
                    ok: true,
                    game: game_name,
                    engine: Some(engine),
                    port: Some(actual_port),
                })
            }
            Err(e) => {
                log::error!("Error iniciando servidor HTTP: {}", e);
                Err(format!("Error al iniciar servidor HTTP: {}", e))
            }
        }
    } else {
        // Detener cualquier servidor web previo
        state.stop_server().await;

        // Si falta el runtime nativo (mkxp-z o EasyRPG), descargarlo ahora
        if matches!(engine.as_str(), "XP" | "VX" | "VXAce" | "2000-2003") {
            let runtimes_dir = state.data_dir.join("runtimes");
            match crate::engine::runtime::ensure_for_engine(&runtimes_dir, &engine).await {
                Ok(Some(msg)) => {
                    log::info!("Runtimes: {}", msg);
                    let _ = app.emit(
                        "runtime_progress",
                        serde_json::json!({ "done": true, "message": msg }),
                    );
                }
                Ok(None) => {}
                Err(e) => log::warn!("No se pudo preparar el runtime para '{}': {}", engine, e),
            }
        }

        // Buscar RTP para mkxp-z (XP/VX/VX Ace) y preparar el wrapper si hace falta
        let cfg = state.config.get().await;
        let rtp_paths: Vec<String> = if matches!(engine.as_str(), "XP" | "VX" | "VXAce") {
            let extra = cfg
                .general
                .rtp_dir
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .map(PathBuf::from);
            crate::engine::rtp::detect(&path, &engine, extra.as_deref(), &state.data_dir).paths
        } else {
            Vec::new()
        };
        let wrapper_root = state.data_dir.join("run");

        // Lanzar juego nativo
        match state
            .process_manager
            .launch_native_game_opts(
                &game_name,
                &path,
                &engine,
                &rtp_paths,
                Some(&wrapper_root),
            )
            .await
        {
            Ok(()) => {
                // Actualizar sesión activa
                let session = crate::core::models::session::ActiveSession {
                    game_name: Some(game_name.clone()),
                    port: None,
                    start_time: Some(
                        std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_secs(),
                    ),
                    running: true,
                };
                state.set_session(session).await;

                let _ = app.emit(
                    "game_launched",
                    serde_json::json!({"game": game_name, "engine": engine}),
                );
                
                Ok(LaunchResult {
                    ok: true,
                    game: game_name,
                    engine: Some(engine),
                    port: None,
                })
            }
            Err(e) => Err(format!("Error al lanzar juego: {}", e)),
        }
    }
}

/// Detiene el juego activo
///
/// # Returns
/// Información del juego detenido
#[command]
pub async fn stop_game(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<StopResult, String> {
    // Obtener sesión actual
    let session = state.get_session().await;

    if !session.running {
        state.stop_server().await;
        return Ok(StopResult {
            ok: true,
            game: None,
            seconds_added: 0,
            total_seconds: 0,
        });
    }

    // Actualizar tiempo de juego
    let mut seconds_added = 0u64;
    let mut total_seconds = 0u64;
    if let Some(ref game_name) = session.game_name {
        if let Some(start_time) = session.start_time {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            let elapsed = now.saturating_sub(start_time);
            seconds_added = elapsed;
            total_seconds = state
                .update_play_time(game_name, elapsed)
                .await
                .unwrap_or(elapsed);
        }
    }

    // Apagar servidor HTTP y cerrar ventana del juego
    state.stop_server().await;
    if let Some(w) = app.get_webview_window("game") {
        let _ = w.close();
    }

    // Detener proceso nativo si existe
    let _ = state.process_manager.stop_active_process().await;

    // Limpiar sesión
    let new_session = crate::core::models::session::ActiveSession::default();
    state.set_session(new_session).await;

    let _ = app.emit(
        "server_stopped",
        serde_json::json!({
            "game": session.game_name,
            "seconds_added": seconds_added,
            "total_seconds": total_seconds
        }),
    );

    Ok(StopResult {
        ok: true,
        game: session.game_name,
        seconds_added,
        total_seconds,
    })
}

/// Alterna el estado de favorito de un juego
///
/// # Arguments
/// * `game_name` - Nombre del juego
/// * `state` - Estado de la aplicación
///
/// # Returns
/// Nuevo estado de favorito
#[command]
pub async fn toggle_favorite(
    game_name: String,
    state: tauri::State<'_, AppState>,
) -> Result<FavoriteResult, String> {
    match state.toggle_favorite(&game_name).await {
        Ok(new_fav) => Ok(FavoriteResult {
            ok: true,
            name: game_name,
            favorite: new_fav,
        }),
        Err(e) => Err(format!("Error al cambiar favorito: {}", e)),
    }
}

/// Extrae archivos ZIP en la carpeta de juegos (100% nativo en Rust)
///
/// # Arguments
/// * `paths` - Lista de rutas a archivos ZIP
/// * `auto_delete` - Eliminar ZIPs después de extraer
/// * `state` - Estado de la aplicación
///
/// # Returns
/// Resultado de la extracción
#[command]
pub async fn extract_zips(
    paths: Vec<String>,
    auto_delete: bool,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<ExtractResult, String> {
    let games_dir = state.config.get_games_dir().await;
    let mut extracted = Vec::new();
    let mut errors = Vec::new();
    let total = paths.len();

    for (idx, path_str) in paths.into_iter().enumerate() {
        let path = PathBuf::from(&path_str);
        let file_label = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&path_str)
            .to_string();
        let _ = app.emit(
            "extraction_progress",
            serde_json::json!({
                "current": idx + 1,
                "total": total,
                "filename": file_label,
                "game": path.file_stem().and_then(|n| n.to_str()).unwrap_or("")
            }),
        );

        if !path.exists() {
            errors.push(format!("No existe: {}", path_str));
            continue;
        }

        if !path.extension().map_or(false, |e| e.to_string_lossy().to_lowercase() == "zip") {
            errors.push(format!("No es un ZIP: {}", path_str));
            continue;
        }

        // Obtener nombre del juego
        let game_name = path
            .file_stem()
            .and_then(|n| n.to_str())
            .unwrap_or("juego")
            .to_string();

        // Crear directorio del juego
        let game_dir = games_dir.join(&game_name);
        if let Err(e) = std::fs::create_dir_all(&game_dir) {
            errors.push(format!("Error creando directorio: {}", e));
            continue;
        }

        // Extraer ZIP usando librería nativa zip de Rust
        let zip_path = path.clone();
        let extract_result = tokio::task::spawn_blocking(move || {
            extract_zip_native(&zip_path, &game_dir)
        })
        .await;

        match extract_result {
            Ok(Ok(())) => {
                extracted.push(game_name);
                if auto_delete {
                    let _ = std::fs::remove_file(&path);
                }
            }
            Ok(Err(e)) => {
                errors.push(format!("Error extrayendo {}: {}", path_str, e));
            }
            Err(e) => {
                errors.push(format!("Error en thread pool: {}", e));
            }
        }
    }

    Ok(ExtractResult {
        extracted,
        errors,
    })
}

/// Detecta el motor de un juego específico
///
/// # Arguments
/// * `game_path` - Ruta al directorio del juego
///
/// # Returns
/// Información del motor detectado
#[command]
pub async fn detect_game_engine(
    game_path: String,
    state: tauri::State<'_, AppState>,
) -> Result<DetectResult, String> {
    let path = PathBuf::from(&game_path);

    if !path.exists() {
        return Err("El directorio del juego no existe".to_string());
    }

    let detector = &state.game_detector;
    
    match detector.detect_engine(&path).await {
        Some((root, engine)) => {
            let engine_label = detector.engine_label(&engine);
            let is_web = detector.is_web_engine(&engine);
            let is_incomplete = detector.is_incomplete(&engine);
            
            Ok(DetectResult {
                ok: true,
                root: root.to_string_lossy().to_string(),
                engine,
                engine_label,
                is_web,
                is_incomplete,
            })
        }
        None => Ok(DetectResult {
            ok: false,
            root: game_path,
            engine: String::new(),
            engine_label: String::new(),
            is_web: false,
            is_incomplete: false,
        }),
    }
}

/// Resultado del lanzamiento de un juego
#[derive(serde::Serialize)]
pub struct LaunchResult {
    pub ok: bool,
    pub game: String,
    pub engine: Option<String>,
    pub port: Option<u16>,
}

/// Resultado de detener un juego
#[derive(serde::Serialize)]
pub struct StopResult {
    pub ok: bool,
    pub game: Option<String>,
    pub seconds_added: u64,
    pub total_seconds: u64,
}

/// Resultado de cambiar favorito
#[derive(serde::Serialize)]
pub struct FavoriteResult {
    pub ok: bool,
    pub name: String,
    pub favorite: bool,
}

/// Resultado de extraer ZIPs
#[derive(serde::Serialize)]
pub struct ExtractResult {
    pub extracted: Vec<String>,
    pub errors: Vec<String>,
}

/// Resultado de rescan
#[derive(serde::Serialize)]
pub struct RescanResult {
    pub extracted: Vec<String>,
    pub errors: Vec<String>,
    pub games: Vec<GameInfo>,
}

/// Resultado de instalar ZIPs
#[derive(serde::Serialize)]
pub struct InstallResult {
    pub copied: Vec<String>,
    pub skipped: Vec<String>,
    pub extracted: Vec<String>,
    pub games: Vec<GameInfo>,
}

/// Reescanea la carpeta de juegos y extrae ZIPs pendientes
///
/// # Arguments
/// * `auto_delete` - Eliminar ZIPs después de extraer
/// * `state` - Estado de la aplicación
///
/// # Returns
/// ZIPs extraídos, errores y lista actualizada de juegos
#[command]
pub async fn rescan_games(
    auto_delete: bool,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<RescanResult, String> {
    let games_dir = state.config.get_games_dir().await;
    let mut extracted = Vec::new();
    let mut errors = Vec::new();

    // Buscar ZIPs en la carpeta de juegos
    if games_dir.exists() {
        let zip_files: Vec<PathBuf> = std::fs::read_dir(&games_dir)
            .map_err(|e| format!("Error leyendo directorio: {}", e))?
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.path().is_file()
                    && e.path()
                        .extension()
                        .map(|ext| ext.to_string_lossy().to_lowercase() == "zip")
                        .unwrap_or(false)
            })
            .map(|e| e.path())
            .collect();

        let total_zips = zip_files.len();
        for (idx, zip_path) in zip_files.iter().enumerate() {
            let game_name = zip_path
                .file_stem()
                .and_then(|n| n.to_str())
                .unwrap_or("juego")
                .to_string();

            let _ = app.emit(
                "extraction_progress",
                serde_json::json!({
                    "current": idx + 1,
                    "total": total_zips,
                    "filename": zip_path.file_name().and_then(|n| n.to_str()).unwrap_or(""),
                    "game": game_name
                }),
            );

            let game_dir = games_dir.join(&game_name);

            // Crear directorio del juego
            if let Err(e) = std::fs::create_dir_all(&game_dir) {
                errors.push(format!("Error creando directorio {}: {}", game_name, e));
                continue;
            }

            // Extraer ZIP
            let zip_clone = zip_path.clone();
            let game_dir_clone = game_dir.clone();
            let extract_result = tokio::task::spawn_blocking(move || {
                extract_zip_native(&zip_clone, &game_dir_clone)
            })
            .await;

            match extract_result {
                Ok(Ok(())) => {
                    extracted.push(game_name);
                    if auto_delete {
                        let _ = std::fs::remove_file(zip_path);
                    }
                }
                Ok(Err(e)) => {
                    errors.push(format!("Error extrayendo {}: {}", zip_path.display(), e));
                }
                Err(e) => {
                    errors.push(format!("Error en thread pool: {}", e));
                }
            }
        }
    }

    // Obtener lista actualizada de juegos
    let games = state.scan_games().await.map_err(|e| e.to_string())?;

    Ok(RescanResult {
        extracted,
        errors,
        games,
    })
}

/// Copia y extrae ZIPs desde rutas locales a la carpeta de juegos
///
/// # Arguments
/// * `paths` - Lista de rutas a archivos ZIP
/// * `auto_delete` - Eliminar ZIPs después de extraer
/// * `state` - Estado de la aplicación
///
/// # Returns
/// ZIPs copiados, saltados, extraídos y lista de juegos
#[command]
pub async fn install_zips(
    paths: Vec<String>,
    auto_delete: bool,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<InstallResult, String> {
    let games_dir = state.config.get_games_dir().await;
    let mut copied = Vec::new();
    let mut skipped = Vec::new();
    let mut extracted = Vec::new();
    let mut errors = Vec::new();

    // Copiar ZIPs a la carpeta de juegos
    for path_str in &paths {
        let path = PathBuf::from(path_str);

        if !path.exists() {
            skipped.push(format!("{}: no existe", path_str));
            continue;
        }

        if !path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase() == "zip")
            .unwrap_or(false)
        {
            skipped.push(format!("{}: no es un ZIP", path_str));
            continue;
        }

        let game_name = path
            .file_stem()
            .and_then(|n| n.to_str())
            .unwrap_or("juego")
            .to_string();

        let dest = games_dir.join(format!("{}.zip", game_name));

        if let Err(e) = std::fs::create_dir_all(&games_dir) {
            skipped.push(format!("{}: error creando directorio: {}", path_str, e));
            continue;
        }

        match std::fs::copy(&path, &dest) {
            Ok(_) => {
                copied.push(dest.to_string_lossy().to_string());
            }
            Err(e) => {
                skipped.push(format!("{}: error copiando: {}", path_str, e));
            }
        }
    }

    // Extraer ZIPs copiados directamente
    let total_copied = copied.len();
    for (idx, zip_path_str) in copied.iter().enumerate() {
        let zip_path = PathBuf::from(zip_path_str);
        let game_name = zip_path
            .file_stem()
            .and_then(|n| n.to_str())
            .unwrap_or("juego")
            .to_string();

        let _ = app.emit(
            "extraction_progress",
            serde_json::json!({
                "current": idx + 1,
                "total": total_copied,
                "filename": zip_path.file_name().and_then(|n| n.to_str()).unwrap_or(""),
                "game": game_name
            }),
        );

        let game_dir = games_dir.join(&game_name);
        if let Err(e) = std::fs::create_dir_all(&game_dir) {
            errors.push(format!("Error creando directorio {}: {}", game_name, e));
            continue;
        }

        let zip_clone = zip_path.clone();
        let game_dir_clone = game_dir.clone();
        let result = tokio::task::spawn_blocking(move || {
            extract_zip_native(&zip_clone, &game_dir_clone)
        })
        .await;

        match result {
            Ok(Ok(())) => {
                extracted.push(game_name);
                if auto_delete {
                    let _ = std::fs::remove_file(&zip_path);
                }
            }
            Ok(Err(e)) => {
                errors.push(format!("Error extrayendo {}: {}", zip_path.display(), e));
            }
            Err(e) => {
                errors.push(format!("Error en thread pool: {}", e));
            }
        }
    }

    // Obtener lista actualizada de juegos
    let games = state.scan_games().await.map_err(|e| e.to_string())?;

    Ok(InstallResult {
        copied,
        skipped,
        extracted,
        games,
    })
}

/// Extrae un archivo ZIP de forma nativa usando la librería `zip`.
/// Copia por streaming para no cargar cada archivo entero en memoria.
fn extract_zip_native(zip_path: &Path, dest_dir: &Path) -> Result<(), String> {
    use std::io::{BufWriter, Write};
    use zip::ZipArchive;

    let file = std::fs::File::open(zip_path)
        .map_err(|e| format!("No se pudo abrir el ZIP: {}", e))?;

    let mut archive = ZipArchive::new(file)
        .map_err(|e| format!("ZIP inválido: {}", e))?;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("Error leyendo entrada {}: {}", i, e))?;

        let out_path = dest_dir.join(entry.mangled_name());

        if entry.is_dir() {
            let _ = std::fs::create_dir_all(&out_path);
        } else {
            if let Some(parent) = out_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }

            let out_file = std::fs::File::create(&out_path)
                .map_err(|e| format!("Error creando {}: {}", out_path.display(), e))?;
            let mut writer = BufWriter::new(out_file);

            std::io::copy(&mut entry, &mut writer)
                .map_err(|e| format!("Error extrayendo {}: {}", entry.name(), e))?;

            writer
                .flush()
                .map_err(|e| format!("Error escribiendo {}: {}", out_path.display(), e))?;
        }
    }

    Ok(())
}
