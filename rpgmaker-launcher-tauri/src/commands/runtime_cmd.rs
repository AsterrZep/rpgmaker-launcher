// ============================================================
//  RPG Maker Launcher - Runtime Commands
// ============================================================
// Comandos IPC para consultar e instalar los runtimes
// (mkxp-z y EasyRPG Player) que usan los juegos nativos.
// ============================================================

use tauri::command;

use crate::core::state::AppState;
use crate::engine::runtime::{self, RuntimeInstall, RuntimeStatus};

/// Devuelve qué runtimes están instalados.
#[command]
pub async fn get_runtimes(state: tauri::State<'_, AppState>) -> Result<RuntimeStatus, String> {
    let dir = state.data_dir.join("runtimes");
    Ok(tokio::task::spawn_blocking(move || runtime::status(&dir))
        .await
        .map_err(|_| "Error en el thread pool".to_string())?)
}

/// Descarga e instala los runtimes que falten.
#[command]
pub async fn ensure_runtimes(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<RuntimeInstall, String> {
    use tauri::Emitter;

    let dir = state.data_dir.join("runtimes");
    let _ = app.emit(
        "runtime_progress",
        serde_json::json!({ "message": "Descargando runtimes (mkxp-z y EasyRPG Player)..." }),
    );
    let report = runtime::ensure_all(&dir).await;
    let _ = app.emit(
        "runtime_progress",
        serde_json::json!({ "done": true, "messages": report.messages }),
    );
    Ok(report)
}
