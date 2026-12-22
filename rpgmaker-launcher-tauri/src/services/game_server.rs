// ============================================================
//  RPG Maker Launcher - Game HTTP Server
// ============================================================
// Servidor HTTP para servir juegos web (MV/MZ).
// Reemplaza el servidor Python con una implementación nativa
// de alto rendimiento usando Axum.
//
// Características:
// - Servidor HTTP concurrente con Tokio
// - Graceful shutdown con canal de señal
// - Soporte para inyección de scripts
// - Gestión de saves vía HTTP
// ============================================================

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use axum::{
    body::Body,
    extract::{Path as AxumPath, Query as AxumQuery, State as AxumState},
    http::{header::CONTENT_TYPE, StatusCode, Uri},
    response::{Html, IntoResponse, Response},
    routing::get,
    Router,
};
use tower_http::cors::{Any, CorsLayer};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot, RwLock};

use crate::core::error::AppResult;

// Scripts inyectados en los juegos (embebidos en el binario)
const SAVE_BRIDGE_JS: &str = include_str!("injected/savebridge.js");
const CHEATS_JS: &str = include_str!("injected/cheats.js");
const REWIND_JS: &str = include_str!("injected/rewind.js");
const GAMEPAD_JS: &str = include_str!("injected/gamepad.js");
const BROWSERKEYS_JS: &str = include_str!("injected/browserkeys.js");
const LIVE_TRANSLATION_JS: &str = include_str!("injected/livetranslation.js");

const JS_MIME: &str = "text/javascript; charset=utf-8";

/// Estado de traducción en vivo, compartido entre el servidor y los comandos.
/// El juego consulta `/__live/translations` y aplica los textos nuevos sin reiniciar.
#[derive(Clone, Default)]
pub struct LiveTranslation {
    overlay: Arc<RwLock<HashMap<String, Vec<u8>>>>,
    pairs: Arc<RwLock<Vec<(String, String)>>>,
    version: Arc<AtomicU64>,
}

impl LiveTranslation {
    /// Reemplaza overlay y pares, y aumenta la versión para avisar al juego.
    pub async fn set(
        &self,
        overlay: HashMap<String, Vec<u8>>,
        pairs: Vec<(String, String)>,
    ) {
        *self.overlay.write().await = overlay;
        *self.pairs.write().await = pairs;
        self.version.fetch_add(1, Ordering::SeqCst);
    }

    /// Reemplaza solo el overlay (compatibilidad y pruebas) y aumenta la versión.
    pub async fn set_overlay(&self, overlay: HashMap<String, Vec<u8>>) {
        *self.overlay.write().await = overlay;
        self.version.fetch_add(1, Ordering::SeqCst);
    }

    pub async fn overlay_get(&self, path: &str) -> Option<Vec<u8>> {
        self.overlay.read().await.get(path).cloned()
    }

    pub async fn snapshot(&self) -> (u64, Vec<(String, String)>) {
        let version = self.version.load(Ordering::SeqCst);
        let pairs = self.pairs.read().await.clone();
        (version, pairs)
    }

    pub async fn version(&self) -> u64 {
        self.version.load(Ordering::SeqCst)
    }
}

/// Estado compartido del servidor (para handlers Axum)
#[derive(Clone)]
pub struct ServerState {
    pub game_dir: PathBuf,
    pub port: u16,
    pub inject_scripts: Arc<RwLock<Vec<String>>>,
    pub config: Arc<RwLock<serde_json::Value>>,
    /// Overlay de traducciones + pares para actualización en vivo.
    pub live: LiveTranslation,
}

/// Handle para controlar el servidor (enviar shutdown signal)
pub struct ServerHandle {
    shutdown_tx: Option<oneshot::Sender<()>>,
    port: u16,
    game_name: String,
}

impl ServerHandle {
    /// Detiene el servidor enviando la señal de shutdown
    pub fn stop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
            log::info!("Servidor HTTP detenido para '{}'", self.game_name);
        }
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn game_name(&self) -> &str {
        &self.game_name
    }
}

/// Servidor HTTP para juegos web
pub struct GameServer {
    state: ServerState,
    shutdown_tx: Option<oneshot::Sender<()>>,
    handle_tx: Option<mpsc::Sender<ServerHandle>>,
}

impl GameServer {
    /// Crea un nuevo servidor de juegos
    pub fn new(game_dir: PathBuf, port: u16) -> Self {
        Self {
            state: ServerState {
                game_dir,
                port,
                inject_scripts: Arc::new(RwLock::new(Vec::new())),
                config: Arc::new(RwLock::new(serde_json::json!({}))),
                live: LiveTranslation::default(),
            },
            shutdown_tx: None,
            handle_tx: None,
        }
    }

    /// Configura el objeto `window.__RPG_CONFIG__` que verán los scripts inyectados
    pub fn set_config(&mut self, config: serde_json::Value) {
        if let Ok(mut guard) = self.state.config.try_write() {
            *guard = config;
        }
    }

    /// Usa un estado de traducción en vivo compartido con la aplicación.
    pub fn set_live_translation(&mut self, live: LiveTranslation) {
        self.state.live = live;
    }

    /// Devuelve el estado de traducción en vivo de este servidor.
    pub fn live_translation(&self) -> LiveTranslation {
        self.state.live.clone()
    }

    /// Registra los JSON parcheados con traducciones que se servirán
    /// en lugar de los archivos originales del juego.
    pub async fn set_translation_overlay(&mut self, overlay: HashMap<String, Vec<u8>>) {
        self.state.live.set_overlay(overlay).await;
    }

    /// Inicia el servidor y retorna el puerto real asignado.
    /// El servidor se ejecuta en un task de Tokio con graceful shutdown.
    /// Devuelve la señal de apagado para que el llamador la conserve viva.
    /// Si el sender se suelta, el servidor se apaga.
    pub fn take_shutdown(&mut self) -> Option<oneshot::Sender<()>> {
        self.shutdown_tx.take()
    }

    pub async fn start(&mut self, game_name: &str) -> AppResult<u16> {
        let addr = SocketAddr::from(([127, 0, 0, 1], self.state.port));

        // Intentar el puerto estable; si está ocupado, usar un puerto libre.
        let listener = match TcpListener::bind(addr).await {
            Ok(l) => l,
            Err(_) => {
                let fallback = SocketAddr::from(([127, 0, 0, 1], 0));
                TcpListener::bind(fallback).await?
            }
        };
        let actual_port = listener.local_addr()?.port();
        self.state.port = actual_port;

        // Crear canal de shutdown
        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
        self.shutdown_tx = Some(shutdown_tx);

        // Crear router
        let app = self.build_router();
        let game_name_owned = game_name.to_string();

        log::info!(
            "Servidor HTTP nativo iniciado para '{}' en http://127.0.0.1:{}",
            game_name_owned,
            actual_port
        );

        // Ejecutar servidor con graceful shutdown
        let game_name_log = game_name_owned.clone();
        tokio::spawn(async move {
            let graceful = axum::serve(listener, app).with_graceful_shutdown(async move {
                let _ = shutdown_rx.await;
                log::info!("Servidor HTTP cerrando graceful para '{}'", game_name_log);
            });

            if let Err(e) = graceful.await {
                log::error!("Error en servidor HTTP: {}", e);
            }

            log::info!("Servidor HTTP terminado para '{}'", game_name_owned);
        });

        Ok(actual_port)
    }

    /// Construye el router con todas las rutas
    fn build_router(&self) -> Router {
        let state = self.state.clone();

        let cors = CorsLayer::new()
            .allow_origin(Any)
            .allow_methods(Any)
            .allow_headers(Any);

        Router::new()
            // Rutas especiales
            .route("/__config.js", get(Self::serve_config_js))
            .route("/__savebridge.js", get(Self::serve_savebridge))
            .route("/__presets.js", get(Self::serve_presets))
            .route("/__rewind.js", get(Self::serve_rewind))
            .route("/__cheats.js", get(Self::serve_cheats))
            .route("/__gamepad.js", get(Self::serve_gamepad))
            .route("/__browserkeys.js", get(Self::serve_browserkeys))
            .route("/__livetranslation.js", get(Self::serve_livetranslation))
            // Traducción en vivo (sondeo con versión)
            .route("/__live/translations", get(Self::handle_live_translations))
            // Save API (Axum 0.7 usa :name)
            .route("/__save/__all", get(Self::handle_save_list))
            .route(
                "/__save/:name",
                get(Self::handle_save_get)
                    .post(Self::handle_save_post)
                    .delete(Self::handle_save_delete),
            )
            // Mods
            .route("/__mods/:name", get(Self::serve_mod))
            // Fallback: archivos estáticos + index.html con inyección
            .fallback(Self::serve_fallback)
            .layer(cors)
            .with_state(state)
    }

    // ── Handlers ────────────────────────────────────────────

    async fn serve_config_js(
        AxumState(state): AxumState<ServerState>,
    ) -> Result<String, StatusCode> {
        let config = state.config.read().await;
        Ok(format!(
            "window.__RPG_CONFIG__ = {};",
            serde_json::to_string(&*config).unwrap_or_default()
        ))
    }

    async fn serve_savebridge() -> impl IntoResponse {
        ([(CONTENT_TYPE, JS_MIME)], SAVE_BRIDGE_JS)
    }

    async fn serve_rewind() -> impl IntoResponse {
        ([(CONTENT_TYPE, JS_MIME)], REWIND_JS)
    }

    async fn serve_cheats() -> impl IntoResponse {
        ([(CONTENT_TYPE, JS_MIME)], CHEATS_JS)
    }

    async fn serve_gamepad() -> impl IntoResponse {
        ([(CONTENT_TYPE, JS_MIME)], GAMEPAD_JS)
    }

    async fn serve_browserkeys() -> impl IntoResponse {
        ([(CONTENT_TYPE, JS_MIME)], BROWSERKEYS_JS)
    }

    async fn serve_livetranslation() -> impl IntoResponse {
        ([(CONTENT_TYPE, JS_MIME)], LIVE_TRANSLATION_JS)
    }

    async fn handle_live_translations(
        AxumState(state): AxumState<ServerState>,
        AxumQuery(query): AxumQuery<HashMap<String, String>>,
    ) -> Result<Response, StatusCode> {
        let (version, pairs) = state.live.snapshot().await;
        let since = query.get("since").and_then(|s| s.parse::<u64>().ok());
        let body = if since == Some(version) {
            serde_json::json!({ "version": version, "unchanged": true })
        } else {
            serde_json::json!({ "version": version, "pairs": pairs })
        };
        Response::builder()
            .header(CONTENT_TYPE, "application/json; charset=utf-8")
            .header("Cache-Control", "no-store")
            .body(Body::from(body.to_string()))
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
    }

    async fn serve_presets(
        AxumState(state): AxumState<ServerState>,
    ) -> Result<String, StatusCode> {
        let presets_path = state.game_dir.join("cheats-presets.json");

        let presets = if presets_path.exists() {
            tokio::fs::read_to_string(&presets_path)
                .await
                .ok()
                .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        } else {
            None
        };

        Ok(format!(
            "window.__RPG_CHEATS_PRESETS__ = {};",
            serde_json::to_string(&presets).unwrap_or_else(|_| "null".to_string())
        ))
    }

    async fn handle_save_list(
        AxumState(state): AxumState<ServerState>,
    ) -> Result<String, StatusCode> {
        let save_dir = state.game_dir.join("save");
        let mut saves = serde_json::Map::new();

        if save_dir.exists() {
            if let Ok(mut entries) = tokio::fs::read_dir(&save_dir).await {
                while let Some(entry) = entries.next_entry().await.unwrap_or(None) {
                    if entry.path().is_file() {
                        if let Ok(data) = tokio::fs::read(entry.path()).await {
                            let b64 = base64::Engine::encode(
                                &base64::engine::general_purpose::STANDARD,
                                &data,
                            );
                            saves.insert(
                                entry.file_name().to_string_lossy().to_string(),
                                serde_json::Value::String(b64),
                            );
                        }
                    }
                }
            }
        }

        serde_json::to_string(&saves).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
    }

    async fn handle_save_get(
        AxumState(state): AxumState<ServerState>,
        AxumPath(name): AxumPath<String>,
    ) -> Result<Vec<u8>, StatusCode> {
        if name.contains('/') || name.contains('\\') || name.contains("..") {
            return Err(StatusCode::BAD_REQUEST);
        }

        let save_path = state.game_dir.join("save").join(&name);
        if !save_path.exists() {
            return Err(StatusCode::NOT_FOUND);
        }

        tokio::fs::read(&save_path)
            .await
            .map_err(|_| StatusCode::NOT_FOUND)
    }

    async fn handle_save_post(
        AxumState(state): AxumState<ServerState>,
        AxumPath(name): AxumPath<String>,
        body: axum::body::Bytes,
    ) -> Result<StatusCode, StatusCode> {
        if name.contains('/') || name.contains('\\') || name.contains("..") {
            return Err(StatusCode::BAD_REQUEST);
        }

        let save_path = state.game_dir.join("save").join(&name);

        if let Some(parent) = save_path.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        }

        tokio::fs::write(&save_path, &body)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        Ok(StatusCode::NO_CONTENT)
    }

    async fn handle_save_delete(
        AxumState(state): AxumState<ServerState>,
        AxumPath(name): AxumPath<String>,
    ) -> Result<StatusCode, StatusCode> {
        if name.contains('/') || name.contains('\\') || name.contains("..") {
            return Err(StatusCode::BAD_REQUEST);
        }

        let save_path = state.game_dir.join("save").join(&name);
        if save_path.exists() {
            tokio::fs::remove_file(&save_path)
                .await
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        }

        Ok(StatusCode::NO_CONTENT)
    }

    async fn serve_mod(
        AxumState(state): AxumState<ServerState>,
        AxumPath(name): AxumPath<String>,
    ) -> Result<Vec<u8>, StatusCode> {
        let mod_path = state.game_dir.join("mods").join(&name);
        if !mod_path.exists() {
            return Err(StatusCode::NOT_FOUND);
        }

        tokio::fs::read(&mod_path)
            .await
            .map_err(|_| StatusCode::NOT_FOUND)
    }

    async fn serve_fallback(
        AxumState(state): AxumState<ServerState>,
        uri: Uri,
    ) -> Result<Response, StatusCode> {
        let req_path = uri.path().trim_start_matches('/');

        // Servir archivos estáticos del juego (js, css, img, audio, data...)
        if !req_path.is_empty() && req_path != "index.html" {
            if req_path.contains("..") || req_path.contains('\\') {
                return Err(StatusCode::BAD_REQUEST);
            }
            let decoded = decode_percent(req_path);

            // Traducciones: servir la versión parcheada si existe
            if let Some(data) = state.live.overlay_get(&decoded).await {
                let mime = if decoded.to_ascii_lowercase().ends_with(".json") {
                    "application/json; charset=utf-8"
                } else {
                    "application/octet-stream"
                };
                let resp = Response::builder()
                    .header(CONTENT_TYPE, mime)
                    .body(Body::from(data))
                    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
                return Ok(resp);
            }

            let file_path = state.game_dir.join(&decoded);
            if file_path.is_file() {
                let data = tokio::fs::read(&file_path)
                    .await
                    .map_err(|_| StatusCode::NOT_FOUND)?;
                let mime = mime_for_path(&file_path);
                let resp = Response::builder()
                    .header(CONTENT_TYPE, mime)
                    .body(Body::from(data))
                    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
                return Ok(resp);
            }
            return Err(StatusCode::NOT_FOUND);
        }

        let index_path = state.game_dir.join("index.html");
        if !index_path.exists() {
            return Err(StatusCode::NOT_FOUND);
        }

        let content = tokio::fs::read_to_string(&index_path)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        let scripts = vec![
            "/__config.js",
            "/__savebridge.js",
            "/__presets.js",
            "/__rewind.js",
            "/__cheats.js",
            "/__gamepad.js",
            "/__browserkeys.js",
            "/__livetranslation.js",
        ];

        let mut modified = content;

        for script in &scripts {
            let tag = format!("<script src=\"{}\"></script>", script);
            if !modified.contains(&tag) {
                if modified.contains("</head>") {
                    modified = modified.replace("</head>", &format!("{}\n</head>", tag));
                } else if modified.contains("</body>") {
                    modified = modified.replace("</body>", &format!("{}\n</body>", tag));
                } else {
                    modified = format!("{}\n{}", modified, tag);
                }
            }
        }

        // Inyectar mods del usuario
        let mods_dir = state.game_dir.join("mods");
        if mods_dir.exists() {
            if let Ok(mut entries) = tokio::fs::read_dir(&mods_dir).await {
                while let Some(entry) = entries.next_entry().await.unwrap_or(None) {
                    if entry.path().is_file() {
                        if let Some(name) = entry.file_name().to_str() {
                            if name.ends_with(".js") {
                                let tag =
                                    format!("<script src=\"/__mods/{}\"></script>", name);
                                if !modified.contains(&tag) {
                                    modified = format!("{}\n{}", modified, tag);
                                }
                            }
                        }
                    }
                }
            }
        }

        Ok(Html(modified).into_response())
    }
}

/// Decodifica secuencias %XX de una ruta URL (mínimo necesario para assets)
fn decode_percent(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
            if let Some(val) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(val);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// Tipo MIME por extensión de archivo
fn mime_for_path(path: &std::path::Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("html") | Some("htm") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        Some("ico") => "image/x-icon",
        Some("ogg") => "audio/ogg",
        Some("m4a") => "audio/mp4",
        Some("mp3") => "audio/mpeg",
        Some("wav") => "audio/wav",
        Some("woff") => "font/woff",
        Some("woff2") => "font/woff2",
        Some("ttf") => "font/ttf",
        Some("otf") => "font/otf",
        Some("wasm") => "application/wasm",
        _ => "application/octet-stream",
    }
}

impl Drop for GameServer {
    fn drop(&mut self) {
        log::info!("GameServer dropped");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[tokio::test]
    async fn test_game_server_creation() {
        let dir = tempdir().unwrap();
        let server = GameServer::new(dir.path().to_path_buf(), 0);
        assert_eq!(server.state.port, 0);
    }

    #[tokio::test]
    async fn test_game_server_start_stop() {
        let dir = tempdir().unwrap();
        let mut server = GameServer::new(dir.path().to_path_buf(), 0);

        let port = server.start(&"test-game").await.unwrap();
        assert!(port > 0);

        // Mantener viva la señal mientras el servidor corre
        let stop = server.take_shutdown();
        assert!(stop.is_some());
        drop(stop);
    }

    #[tokio::test]
    async fn test_serves_injected_scripts_and_static_assets() {
        let dir = tempdir().unwrap();
        let game_dir = dir.path();
        std::fs::write(
            game_dir.join("index.html"),
            "<html><head></head><body>Hola</body></html>",
        )
        .unwrap();
        std::fs::create_dir_all(game_dir.join("js")).unwrap();
        std::fs::write(game_dir.join("js").join("game.js"), "window.game=1;").unwrap();

        let mut server = GameServer::new(game_dir.to_path_buf(), 0);
        let port = server.start("test").await.unwrap();
        let _stop = server.take_shutdown();
        let base = format!("http://127.0.0.1:{}", port);
        let client = reqwest::Client::new();

        // index.html con scripts inyectados
        let html = client.get(format!("{}/", base)).send().await.unwrap().text().await.unwrap();
        assert!(html.contains("/__config.js"));
        assert!(html.contains("/__savebridge.js"));
        assert!(html.contains("/__cheats.js"));
        assert!(html.contains("/__rewind.js"));
        assert!(html.contains("/__gamepad.js"));
        assert!(html.contains("/__browserkeys.js"));

        // JS estático con MIME correcto
        let resp = client
            .get(format!("{}/js/game.js", base))
            .send()
            .await
            .unwrap();
        let ct = resp
            .headers()
            .get(CONTENT_TYPE)
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        assert!(ct.starts_with("text/javascript"), "content-type inesperado: {}", ct);
        assert_eq!(resp.text().await.unwrap(), "window.game=1;");

        // Scripts inyectados servidos con 200
        for script in [
            "__config.js",
            "__savebridge.js",
            "__presets.js",
            "__rewind.js",
            "__cheats.js",
            "__gamepad.js",
            "__browserkeys.js",
        ] {
            let r = client
                .get(format!("{}/{}", base, script))
                .send()
                .await
                .unwrap();
            assert_eq!(r.status(), 200, "fallo sirviendo {}", script);
        }
    }

    #[tokio::test]
    async fn test_live_translations_endpoint() {
        let dir = tempdir().unwrap();
        let game_dir = dir.path();
        std::fs::write(
            game_dir.join("index.html"),
            "<html><head></head><body>x</body></html>",
        )
        .unwrap();

        let mut server = GameServer::new(game_dir.to_path_buf(), 0);
        let live = server.live_translation();
        let mut overlay = HashMap::new();
        overlay.insert(
            "data/System.json".to_string(),
            b"{\"gameTitle\":\"Hola\"}".to_vec(),
        );
        live.set(overlay, vec![("Hello".to_string(), "Hola".to_string())])
            .await;

        let port = server.start("test").await.unwrap();
        let _stop = server.take_shutdown();
        let base = format!("http://127.0.0.1:{}", port);
        let client = reqwest::Client::new();

        let index = client
            .get(format!("{}/", base))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(index.contains("/__livetranslation.js"));

        let script = client
            .get(format!("{}/__livetranslation.js", base))
            .send()
            .await
            .unwrap();
        assert_eq!(script.status(), 200);

        let v1: serde_json::Value = client
            .get(format!("{}/__live/translations", base))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let version = v1["version"].as_u64().unwrap();
        assert_eq!(v1["pairs"][0][0], "Hello");
        assert_eq!(v1["pairs"][0][1], "Hola");

        let same: serde_json::Value = client
            .get(format!(
                "{}/__live/translations?since={}",
                base, version
            ))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(same["unchanged"], true);
        assert!(same.get("pairs").is_none());

        // Al guardar cambios sube la versión y llegan los pares nuevos
        live.set(
            HashMap::new(),
            vec![("Hello".to_string(), "Saludos".to_string())],
        )
        .await;
        let v2: serde_json::Value = client
            .get(format!(
                "{}/__live/translations?since={}",
                base, version
            ))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(v2["version"].as_u64().unwrap() > version);
        assert_eq!(v2["pairs"][0][1], "Saludos");
    }

    #[tokio::test]
    async fn test_save_api_post_get_delete() {
        let dir = tempdir().unwrap();
        let game_dir = dir.path();
        std::fs::write(game_dir.join("index.html"), "<html></html>").unwrap();

        let mut server = GameServer::new(game_dir.to_path_buf(), 0);
        let port = server.start("test").await.unwrap();
        let _stop = server.take_shutdown();
        let base = format!("http://127.0.0.1:{}", port);
        let client = reqwest::Client::new();

        // POST (nombre con espacio, como en MV: "RPG File1")
        let post = client
            .post(format!("{}/__save/RPG%20File1", base))
            .body("{\"party\":{\"_gold\":50}}")
            .send()
            .await
            .unwrap();
        assert_eq!(post.status(), 204);

        // GET
        let got = client
            .get(format!("{}/__save/RPG%20File1", base))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert_eq!(got, "{\"party\":{\"_gold\":50}}");

        // Lista __all
        let all = client
            .get(format!("{}/__save/__all", base))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(all.contains("RPG File1"));

        // DELETE
        let del = client
            .delete(format!("{}/__save/RPG%20File1", base))
            .send()
            .await
            .unwrap();
        assert_eq!(del.status(), 204);
        let after = client
            .get(format!("{}/__save/RPG%20File1", base))
            .send()
            .await
            .unwrap();
        assert_eq!(after.status(), 404);
    }

    #[tokio::test]
    async fn test_translation_overlay_serves_patched_json() {
        let dir = tempdir().unwrap();
        let game_dir = dir.path();
        std::fs::write(game_dir.join("index.html"), "<html></html>").unwrap();
        std::fs::create_dir_all(game_dir.join("data")).unwrap();
        let original = r#"{"gameTitle":"Original"}"#;
        let patched = r#"{"gameTitle":"Traducido"}"#;
        std::fs::write(game_dir.join("data/System.json"), original).unwrap();

        let mut server = GameServer::new(game_dir.to_path_buf(), 0);
        let mut overlay = HashMap::new();
        overlay.insert("data/System.json".to_string(), patched.as_bytes().to_vec());
        server.set_translation_overlay(overlay).await;

        let port = server.start("test").await.unwrap();
        let _stop = server.take_shutdown();
        let base = format!("http://127.0.0.1:{}", port);
        let client = reqwest::Client::new();

        let body = client
            .get(format!("{}/data/System.json", base))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert_eq!(body, patched);

        // El archivo en disco no se modificó
        let disk = std::fs::read_to_string(game_dir.join("data/System.json")).unwrap();
        assert_eq!(disk, original);

        // Un archivo sin overlay se sirve normal
        std::fs::write(game_dir.join("data/Other.json"), r#"{"x":1}"#).unwrap();
        let other = client
            .get(format!("{}/data/Other.json", base))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert_eq!(other, r#"{"x":1}"#);
    }
}
