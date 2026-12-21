// ============================================================
//  RPG Maker Launcher - RTP Commands
// ============================================================
// Comando IPC para comprobar si a un juego le faltan los
// paquetes de recursos RTP (XP / VX / VX Ace / 2000-2003).
// ============================================================

use std::path::PathBuf;
use tauri::command;

use crate::core::state::AppState;
use crate::engine::rtp::{self, RtpStatus};

/// Comprueba el estado de los RTP de un juego.
#[command]
pub async fn check_rtp(
    game_path: String,
    engine: String,
    state: tauri::State<'_, AppState>,
) -> Result<RtpStatus, String> {
    let path = PathBuf::from(&game_path);
    if !path.exists() {
        return Err("El directorio del juego no existe".to_string());
    }

    let cfg = state.config.get().await;
    let extra = cfg
        .general
        .rtp_dir
        .filter(|s| !s.trim().is_empty())
        .map(|s| PathBuf::from(s.trim()));
    let data_dir = state.data_dir.clone();

    tokio::task::spawn_blocking(move || rtp::detect(&path, &engine, extra.as_deref(), &data_dir))
        .await
        .map_err(|_| "Error en el thread pool".to_string())
}
