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

        let mut cmd = match engine {
            "2000-2003" => {
                if let Some(easyrpg) = Self::find_in_path("easyrpg-player") {
                    let mut c = Command::new(easyrpg);
                    c.arg(game_dir);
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
                // Preferir mkxp-z; si no está, usar Wine con el .exe del juego
                match self.find_mkxpz() {
                    Ok(mkxpz) => {
                        let mut c = Command::new(mkxpz);
                        c.current_dir(game_dir);
                        c.env("SRCDIR", game_dir);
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
                    Err(_) => self.wine_for_exe(
                        game_dir,
                        &["Game.exe"],
                        &format!("RPG Maker {}", engine),
                    )?,
                }
            }
            _ => return Err(AppError::UnsupportedEngine(engine.to_string())),
        };

        let child = cmd
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| AppError::ProcessError(format!("No se pudo lanzar juego: {}", e)))?;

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

    /// Busca un ejecutable en PATH
    fn find_in_path(name: &str) -> Option<PathBuf> {
        let path = std::env::var_os("PATH")?;
        std::env::split_paths(&path)
            .map(|dir| dir.join(name))
            .find(|p| p.is_file())
    }

    /// Busca Wine en PATH y rutas habituales
    fn find_wine() -> Option<PathBuf> {
        if let Some(p) = Self::find_in_path("wine") {
            return Some(p);
        }
        ["/usr/bin/wine", "/usr/local/bin/wine", "/usr/games/wine"]
            .iter()
            .map(PathBuf::from)
            .find(|p| p.is_file())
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

    /// Busca el runtime mkxp-z
    fn find_mkxpz(&self) -> AppResult<PathBuf> {
        let mut candidates: Vec<PathBuf> = Vec::new();

        // `runtimes/` junto al binario o en sus carpetas superiores
        if let Ok(exe) = std::env::current_exe() {
            let mut dir = exe.parent();
            for _ in 0..4 {
                if let Some(d) = dir {
                    candidates.push(d.join("runtimes").join("mkxp-z"));
                    dir = d.parent();
                }
            }
        }
        if let Ok(cwd) = std::env::current_dir() {
            candidates.push(cwd.join("runtimes").join("mkxp-z"));
        }
        if let Some(home) = std::env::var_os("HOME") {
            candidates.push(
                PathBuf::from(home)
                    .join(".local/share/rpgmaker-launcher/runtimes/mkxp-z"),
            );
        }
        for p in ["/usr/bin/mkxp-z", "/usr/local/bin/mkxp-z", "/usr/games/mkxp-z"] {
            candidates.push(PathBuf::from(p));
        }
        if let Some(p) = Self::find_in_path("mkxp-z") {
            candidates.push(p);
        }
        if let Some(p) = Self::find_in_path("mkxp-z.x86_64") {
            candidates.push(p);
        }

        for candidate in candidates {
            if candidate.is_file() {
                return Ok(candidate);
            }
        }

        Err(AppError::LauncherError(
            "Runtime mkxp-z no encontrado".into(),
        ))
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
