// ============================================================
//  RPG Maker Launcher - Process Manager
// ============================================================
// Gestión de procesos de juegos: lanzamiento, monitoreo,
// y limpieza de procesos huérfanos.
// ============================================================

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::Mutex;

use crate::core::error::{AppError, AppResult};
use crate::core::models::session::ProcessStatus;
use crate::core::ports::process_port::ProcessPort;

/// Gestor de procesos de juegos
pub struct ProcessManager {
    active_process: Arc<Mutex<Option<Child>>>,
    start_time: Arc<Mutex<Option<Instant>>>,
    game_name: Arc<Mutex<Option<String>>>,
}

impl ProcessManager {
    /// Crea un nuevo gestor de procesos
    pub fn new() -> Self {
        Self {
            active_process: Arc::new(Mutex::new(None)),
            start_time: Arc::new(Mutex::new(None)),
            game_name: Arc::new(Mutex::new(None)),
        }
    }

    /// Lanza un juego web (MV/MZ) con servidor HTTP
    pub async fn launch_web_game(
        &self,
        game_name: &str,
        _game_dir: &PathBuf,
        port: u16,
    ) -> AppResult<()> {
        // Detener proceso activo anterior
        self.stop_active_process().await?;

        // NOTA: El servidor HTTP ahora se ejecuta via Axum en game_server.rs
        // Esta función se mantiene por compatibilidad pero el servidor real
        // se inicia desde game_cmd.rs usando GameServer::start()
        log::warn!(
            "launch_web_game() está obsoleto. Usa GameServer en game_server.rs"
        );

        // Guardar información del proceso activo
        let mut start = self.start_time.lock().await;
        *start = Some(Instant::now());

        let mut name = self.game_name.lock().await;
        *name = Some(game_name.to_string());

        log::info!("Juego web lanzado: {} en puerto {} (usando Axum nativo)", game_name, port);
        Ok(())
    }

    /// Lanza un juego nativo (XP/VX/VX Ace/2000-2003)
    pub async fn launch_native_game(
        &self,
        game_name: &str,
        game_dir: &PathBuf,
        engine: &str,
    ) -> AppResult<()> {
        self.launch_native_game_opts(game_name, game_dir, engine, &[], None).await
    }

    /// Lanza un juego nativo con rutas RTP opcionales.
    /// Si hay RTP y el juego no trae su propio `mkxp.json`, se crea un
    /// wrapper temporal para que mkxp-z los cargue sin tocar el juego.
    pub async fn launch_native_game_opts(
        &self,
        game_name: &str,
        game_dir: &PathBuf,
        engine: &str,
        rtp_paths: &[String],
        wrapper_root: Option<&Path>,
    ) -> AppResult<()> {
        // Detener proceso activo anterior
        self.stop_active_process().await?;

        let mut used_emulator = false;
        let mut cmd = match engine {
            "2000-2003" => {
                if let Some(easyrpg) = Self::find_easyrpg() {
                    let mut c = Command::new(&easyrpg);
                    c.arg(game_dir);
                    // El AppImage se ejecuta sin FUSE: se extrae solo al arrancar
                    if easyrpg
                        .file_name()
                        .map(|n| n.to_string_lossy().to_lowercase().ends_with(".appimage"))
                        .unwrap_or(false)
                    {
                        c.env("APPIMAGE_EXTRACT_AND_RUN", "1");
                    }
                    used_emulator = true;
                    c
                } else {
                    // Respaldo: ejecutar RPG_RT.exe con Wine
                    self.wine_for_exe(game_dir, &["RPG_RT.exe"], "RPG Maker 2000/2003")?
                }
            }
            "renpy" => self.renpy_command(game_dir)?,
            "renpy-win" => {
                let wine = Self::find_wine().ok_or_else(|| {
                    AppError::ProcessError(
                        "Ren'Py para Windows necesita Wine instalado".into(),
                    )
                })?;
                let exe = Self::find_game_exe(game_dir, &[]).ok_or_else(|| {
                    AppError::ProcessError("No se encontró el .exe de Ren'Py".into())
                })?;
                Self::wine_command(&wine, &exe, game_dir)
            }
            "VXAce" | "VX" | "XP" => {
                // Muchos juegos usan scripts con funciones de Windows que mkxp-z
                // no emula (Win32API, etc.). Si Wine está instalado y existe
                // Game.exe, es la opción más fiable; si no, mkxp-z nativo.
                let wine_launch = if Self::find_wine().is_some() && !game_dir.join("mkxp.json").exists() {
                    self.wine_for_exe(game_dir, &["Game.exe"], &format!("RPG Maker {}", engine)).ok()
                } else {
                    None
                };

                if let Some(c) = wine_launch {
                    log::info!("Lanzando '{}' con Wine (juego RPG Maker para Windows)", game_name);
                    c
                } else {
                    let mkxpz = self.find_mkxpz()?;
                    used_emulator = true;
                    let mut c = Command::new(mkxpz);
                    c.current_dir(game_dir);
                    c.env("SRCDIR", game_dir);
                    // En sesiones Wayland/XWayland SDL puede elegir Wayland y
                    // fallar al crear la ventana (EGL); forzar X11 si hay DISPLAY.
                    if std::env::var_os("DISPLAY").is_some() {
                        c.env("SDL_VIDEODRIVER", "x11");
                    }
                    if !rtp_paths.is_empty() && !game_dir.join("mkxp.json").exists() {
                        if let Some(root) = wrapper_root {
                            if let Some(dir) = crate::engine::rtp::write_mkxp_wrapper(
                                root,
                                game_name,
                                game_dir,
                                rtp_paths,
                            ) {
                                c.current_dir(dir);
                            }
                        }
                    }
                    c
                }
            }
            _ => return Err(AppError::UnsupportedEngine(engine.to_string())),
        };

        let mut child = cmd
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| AppError::ProcessError(format!("No se pudo lanzar juego: {}", e)))?;

        // Si mkxp-z o EasyRPG terminan solos al arrancar (por ejemplo,
        // un juego usa funciones de Windows que no emulan), reintentar con Wine.
        if used_emulator {
            tokio::time::sleep(std::time::Duration::from_millis(2000)).await;
            let exited = matches!(child.try_wait(), Ok(Some(_)));
            if exited {
                log::warn!(
                    "El runtime nativo terminó al arrancar '{}'; probando con Wine",
                    game_name
                );
                let preferred: &[&str] = if engine == "2000-2003" {
                    &["RPG_RT.exe"]
                } else {
                    &["Game.exe"]
                };
                match self.wine_for_exe(game_dir, preferred, &format!("RPG Maker {}", engine)) {
                    Ok(mut wcmd) => {
                        child = wcmd
                            .stdout(Stdio::null())
                            .stderr(Stdio::null())
                            .spawn()
                            .map_err(|e| {
                                AppError::ProcessError(format!("No se pudo lanzar con Wine: {}", e))
                            })?;
                        log::info!("Juego relaunchado con Wine: {}", game_name);
                    }
                    Err(e) => log::warn!("No se pudo usar Wine como respaldo: {}", e),
                }
            }
        }

        // Guardar información del proceso activo
        let mut active = self.active_process.lock().await;
        *active = Some(child);

        let mut start = self.start_time.lock().await;
        *start = Some(Instant::now());

        let mut name = self.game_name.lock().await;
        *name = Some(game_name.to_string());

        log::info!("Juego nativo lanzado: {} [{}]", game_name, engine);
        Ok(())
    }

    /// Detiene el proceso activo
    pub async fn stop_active_process(&self) -> AppResult<(Option<String>, Option<u64>)> {
        let mut active = self.active_process.lock().await;
        let mut start = self.start_time.lock().await;
        let mut name = self.game_name.lock().await;

        if let Some(mut child) = active.take() {
            let elapsed = start.take().map(|s| s.elapsed().as_secs());
            let game_name = name.take();

            // Intentar terminate gracefully
            let _ = child.kill();

            // Esperar a que termine
            let _ = child.wait();

            log::info!(
                "Proceso detenido: {:?} ({} segundos)",
                game_name,
                elapsed.unwrap_or(0)
            );

            return Ok((game_name, elapsed));
        }

        Ok((None, None))
    }

    /// Obtiene el estado del proceso activo
    pub async fn get_status(&self) -> ProcessStatus {
        let mut active = self.active_process.lock().await;
        let start = self.start_time.lock().await;
        let name = self.game_name.lock().await;

        if let Some(ref mut child) = *active {
            let running = child.try_wait().ok().flatten().is_none();
            let elapsed = start.map(|s| s.elapsed().as_secs());

            ProcessStatus {
                game_name: name.clone(),
                running,
                elapsed_seconds: elapsed,
            }
        } else {
            ProcessStatus {
                game_name: None,
                running: false,
                elapsed_seconds: None,
            }
        }
    }

    /// Carpeta de runtimes del lanzador (mkxp-z / EasyRPG descargados)
    fn runtimes_dir() -> PathBuf {
        crate::core::config::ConfigManager::data_dir().join("runtimes")
    }

    /// Busca Wine en PATH y rutas habituales
    fn find_wine() -> Option<PathBuf> {
        crate::engine::runtime::wine_path()
    }

    /// Busca EasyRPG Player (sistema o AppImage descargado)
    fn find_easyrpg() -> Option<PathBuf> {
        crate::engine::runtime::easyrpg_path(&Self::runtimes_dir())
    }

    /// Busca el .exe principal del juego. Prefiere los nombres indicados.
    fn find_game_exe(game_dir: &Path, preferred: &[&str]) -> Option<PathBuf> {
        let entries = std::fs::read_dir(game_dir).ok()?;
        let mut others: Vec<PathBuf> = Vec::new();

        for entry in entries.filter_map(|e| e.ok()) {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let lower = entry.file_name().to_string_lossy().to_lowercase();
            if !lower.ends_with(".exe") {
                continue;
            }
            if preferred.iter().any(|p| lower == p.to_lowercase()) {
                return Some(path);
            }
            // Ignorar instaladores y utilidades
            if lower.starts_with("unins")
                || lower.contains("vcredist")
                || lower.contains("dxsetup")
                || lower.contains("update")
                || lower.contains("setup")
            {
                continue;
            }
            others.push(path);
        }

        others.sort();
        others.into_iter().next()
    }

    /// Comando para ejecutar un .exe de Windows con Wine
    fn wine_command(wine: &Path, exe: &Path, game_dir: &Path) -> Command {
        let mut c = Command::new(wine);
        c.arg(exe);
        c.current_dir(game_dir);
        c.env("WINEDEBUG", "-all");
        // Evitar avisos de Gecko/Mono al primer arranque
        c.env("WINEDLLOVERRIDES", "mscoree,mshtml=");
        c
    }

    /// Lanza un .exe con Wine si existe Wine y el ejecutable.
    fn wine_for_exe(
        &self,
        game_dir: &Path,
        preferred: &[&str],
        label: &str,
    ) -> AppResult<Command> {
        let wine = Self::find_wine().ok_or_else(|| {
            AppError::ProcessError(format!(
                "No hay runtime para {} (instala mkxp-z, EasyRPG o Wine)",
                label
            ))
        })?;
        let exe = Self::find_game_exe(game_dir, preferred).ok_or_else(|| {
            AppError::ProcessError(format!("No se encontró el .exe del juego {}", label))
        })?;
        Ok(Self::wine_command(&wine, &exe, game_dir))
    }

    /// Prepara el lanzamiento de Ren'Py: script Linux o .exe con Wine.
    fn renpy_command(&self, game_dir: &Path) -> AppResult<Command> {
        if let Ok(sh) = self.find_renpy_launcher(game_dir) {
            let mut c = Command::new(sh);
            c.current_dir(game_dir);
            return Ok(c);
        }
        if let Some(wine) = Self::find_wine() {
            if let Some(exe) = Self::find_game_exe(game_dir, &[]) {
                return Ok(Self::wine_command(&wine, &exe, game_dir));
            }
        }
        Err(AppError::LauncherError(
            "No se encontró script de lanzamiento de Ren'Py".into(),
        ))
    }

    /// Busca el script de lanzamiento de Ren'Py.
    /// Prefiere el .sh con el mismo nombre que el .exe del juego.
    fn find_renpy_launcher(&self, game_dir: &Path) -> AppResult<PathBuf> {
        let mut scripts: Vec<PathBuf> = Vec::new();
        for entry in std::fs::read_dir(game_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_file() {
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    if name.ends_with(".sh") && !name.starts_with('.') {
                        scripts.push(path);
                    }
                }
            }
        }
        scripts.sort();

        let exe_stem = Self::find_game_exe(game_dir, &[])
            .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().to_lowercase()));
        let chosen = exe_stem
            .and_then(|stem| {
                scripts.iter().find(|p| {
                    p.file_stem()
                        .map(|s| s.to_string_lossy().to_lowercase() == stem)
                        .unwrap_or(false)
                })
            })
            .cloned()
            .or_else(|| scripts.into_iter().next());

        let script = chosen.ok_or_else(|| {
            AppError::LauncherError("No se encontró script de lanzamiento de Ren'Py".into())
        })?;
        Self::ensure_executable(&script);
        Ok(script)
    }

    /// Da permiso de ejecución al script si le falta.
    #[cfg(unix)]
    fn ensure_executable(path: &Path) {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(path) {
            let mut perms = meta.permissions();
            if perms.mode() & 0o111 == 0 {
                perms.set_mode(perms.mode() | 0o100);
                let _ = std::fs::set_permissions(path, perms);
            }
        }
    }

    #[cfg(not(unix))]
    fn ensure_executable(_path: &Path) {}

    /// Busca el runtime mkxp-z (descargado, del proyecto o del sistema)
    fn find_mkxpz(&self) -> AppResult<PathBuf> {
        crate::engine::runtime::mkxpz_path(&Self::runtimes_dir()).ok_or_else(|| {
            AppError::LauncherError("Runtime mkxp-z no encontrado".into())
        })
    }

    /// Calcula el tiempo de juego total para un juego
    pub async fn calculate_play_time(&self, game_name: &str, state_file: &PathBuf) -> u64 {
        let mut total = 0u64;

        // Cargar tiempo previo del estado
        if let Ok(content) = std::fs::read_to_string(state_file) {
            if let Ok(state) = serde_json::from_str::<serde_json::Value>(&content) {
                if let Some(games) = state.get("games") {
                    if let Some(game) = games.get(game_name) {
                        total = game
                            .get("seconds")
                            .and_then(|s| s.as_u64())
                            .unwrap_or(0);
                    }
                }
            }
        }

        // Agregar tiempo de la sesión actual
        let start = self.start_time.lock().await;
        if let Some(start_time) = *start {
            total += start_time.elapsed().as_secs();
        }

        total
    }
}

impl ProcessPort for ProcessManager {
    async fn launch_web_game(&self, game_name: &str, game_dir: &PathBuf, port: u16) -> AppResult<()> {
        ProcessManager::launch_web_game(self, game_name, game_dir, port).await
    }

    async fn launch_native_game(&self, game_name: &str, game_dir: &PathBuf, engine: &str) -> AppResult<()> {
        ProcessManager::launch_native_game(self, game_name, game_dir, engine).await
    }

    async fn stop_active_process(&self) -> AppResult<(Option<String>, Option<u64>)> {
        ProcessManager::stop_active_process(self).await
    }

    async fn get_status(&self) -> ProcessStatus {
        ProcessManager::get_status(self).await
    }

    async fn calculate_play_time(&self, game_name: &str, state_file: &PathBuf) -> u64 {
        ProcessManager::calculate_play_time(self, game_name, state_file).await
    }
}

impl Default for ProcessManager {
    fn default() -> Self {
        Self::new()
    }
}
