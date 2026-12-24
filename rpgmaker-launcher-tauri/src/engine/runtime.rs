// ============================================================
//  RPG Maker Launcher - Runtime Manager
// ============================================================
// Descarga y gestiona los runtimes que necesitan los juegos
// nativos para iniciar sin que el usuario instale nada:
// - mkxp-z: RPG Maker XP / VX / VX Ace (binario oficial)
// - EasyRPG Player: RPG Maker 2000 / 2003 (AppImage oficial)
// Wine se usa como respaldo si el usuario lo tiene instalado.
// ============================================================

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;

/// URL fija de respaldo del build oficial de mkxp-z (Ubuntu xenial x86_64).
/// Se usa solo si la API de GitHub no responde.
const MXKPZ_FALLBACK_URL: &str = "https://nightly.link/mkxp-z/mkxp-z/actions/runs/44971132051/mkxp-z.linux.ubuntu.xenial.x86_64.dev-a8f9d9e.zip";

/// AppImage oficial de EasyRPG Player (x86_64).
const EASYRPG_APPIMAGE_URL: &str = "https://download.opensuse.org/repositories/home:/easyrpg/AppImage/easyrpg-player-latest-x86_64.AppImage";

/// Evita descargas simultáneas si la app y el usuario piden runtimes a la vez.
static ENSURE_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Estado de los runtimes disponibles.
#[derive(Debug, Clone, Serialize)]
pub struct RuntimeStatus {
    pub mkxpz: bool,
    pub easyrpg: bool,
    pub wine: bool,
    pub dir: String,
}

/// Resultado de instalar runtimes.
#[derive(Debug, Clone, Serialize)]
pub struct RuntimeInstall {
    pub mkxpz: bool,
    pub easyrpg: bool,
    pub wine: bool,
    pub messages: Vec<String>,
}

/// Busca un ejecutable en PATH.
fn find_in_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|p| p.is_file())
}

/// Busca el binario de mkxp-z.
/// Revisa la carpeta de runtimes, la carpeta `runtimes/` del proyecto
/// (modo desarrollo), PATH y rutas del sistema.
pub fn mkxpz_path(runtimes_dir: &Path) -> Option<PathBuf> {
    let mut candidates = vec![
        runtimes_dir.join("mkxp-z"),
        runtimes_dir.join("mkxp-z").join("mkxp-z.x86_64"),
    ];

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
    for p in ["/usr/bin/mkxp-z", "/usr/local/bin/mkxp-z", "/usr/games/mkxp-z"] {
        candidates.push(PathBuf::from(p));
    }
    if let Some(p) = find_in_path("mkxp-z") {
        candidates.push(p);
    }
    if let Some(p) = find_in_path("mkxp-z.x86_64") {
        candidates.push(p);
    }

    candidates.into_iter().find(|p| p.is_file())
}

/// Busca EasyRPG Player (binario del sistema o AppImage descargado).
pub fn easyrpg_path(runtimes_dir: &Path) -> Option<PathBuf> {
    let mut candidates = vec![runtimes_dir.join("easyrpg-player")];
    for p in ["/usr/bin/easyrpg-player", "/usr/local/bin/easyrpg-player", "/usr/games/easyrpg-player"] {
        candidates.push(PathBuf::from(p));
    }
    if let Some(p) = find_in_path("easyrpg-player") {
        candidates.push(p);
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// Busca Wine en PATH y rutas habituales.
pub fn wine_path() -> Option<PathBuf> {
    if let Some(p) = find_in_path("wine") {
        return Some(p);
    }
    ["/usr/bin/wine", "/usr/local/bin/wine", "/usr/games/wine"]
        .iter()
        .map(PathBuf::from)
        .find(|p| p.is_file())
}

/// Devuelve el estado actual de los runtimes.
pub fn status(runtimes_dir: &Path) -> RuntimeStatus {
    RuntimeStatus {
        mkxpz: mkxpz_path(runtimes_dir).is_some(),
        easyrpg: easyrpg_path(runtimes_dir).is_some(),
        wine: wine_path().is_some(),
        dir: runtimes_dir.to_string_lossy().to_string(),
    }
}

/// Descarga mkxp-z y EasyRPG Player si faltan.
pub async fn ensure_all(runtimes_dir: &Path) -> RuntimeInstall {
    let _guard = ENSURE_LOCK.lock().await;
    install_missing(runtimes_dir, true).await
}

/// Descarga solo el runtime que necesita el motor indicado.
/// Devuelve un mensaje si instaló algo, o `None` si ya estaba.
pub async fn ensure_for_engine(runtimes_dir: &Path, engine: &str) -> Result<Option<String>, String> {
    let _guard = ENSURE_LOCK.lock().await;
    let _ = std::fs::create_dir_all(runtimes_dir);

    match engine {
        "XP" | "VX" | "VXAce" => {
            if mkxpz_path(runtimes_dir).is_some() {
                return Ok(None);
            }
            install_mkxpz(runtimes_dir).await.map(Some)
        }
        "2000-2003" => {
            if easyrpg_path(runtimes_dir).is_some() {
                return Ok(None);
            }
            install_easyrpg(runtimes_dir).await.map(Some)
        }
        _ => Ok(None),
    }
}

async fn install_missing(runtimes_dir: &Path, include_easyrpg: bool) -> RuntimeInstall {
    let _ = std::fs::create_dir_all(runtimes_dir);
    let mut messages = Vec::new();

    if mkxpz_path(runtimes_dir).is_none() {
        match install_mkxpz(runtimes_dir).await {
            Ok(msg) => {
                log::info!("Runtimes: {}", msg);
                messages.push(msg);
            }
            Err(e) => {
                log::warn!("Runtimes: mkxp-z: {}", e);
                messages.push(format!("mkxp-z: {}", e));
            }
        }
    } else {
        messages.push("mkxp-z ya está instalado".to_string());
    }

    if include_easyrpg {
        if easyrpg_path(runtimes_dir).is_none() {
            match install_easyrpg(runtimes_dir).await {
                Ok(msg) => {
                    log::info!("Runtimes: {}", msg);
                    messages.push(msg);
                }
                Err(e) => {
                    log::warn!("Runtimes: EasyRPG Player: {}", e);
                    messages.push(format!("EasyRPG Player: {}", e));
                }
            }
        } else {
            messages.push("EasyRPG Player ya está instalado".to_string());
        }
    }

    RuntimeInstall {
        mkxpz: mkxpz_path(runtimes_dir).is_some(),
        easyrpg: easyrpg_path(runtimes_dir).is_some(),
        wine: wine_path().is_some(),
        messages,
    }
}

fn http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent("rpgmaker-launcher")
        .timeout(Duration::from_secs(240))
        .build()
        .map_err(|e| format!("No se pudo crear el cliente HTTP: {}", e))
}

/// Pide a la API de GitHub el último build oficial de mkxp-z para
/// esta arquitectura. Prefiere el build Ubuntu (glibc más antiguo).
async fn resolve_mkxpz_url(client: &reqwest::Client) -> Option<(String, String)> {
    let runs_url = "https://api.github.com/repos/mkxp-z/mkxp-z/actions/workflows/autobuild.yml/runs?branch=dev&status=success&per_page=5";
    let runs: serde_json::Value = client.get(runs_url).send().await.ok()?.json().await.ok()?;
    let want_arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "x86_64",
        _ => return None,
    };

    for run in runs.get("workflow_runs")?.as_array()? {
        let run_id = run.get("id")?.as_u64()?;
        let art_url = format!(
            "https://api.github.com/repos/mkxp-z/mkxp-z/actions/runs/{}/artifacts?per_page=100",
            run_id
        );
        let arts: serde_json::Value = match client.get(&art_url).send().await {
            Ok(r) => match r.json().await {
                Ok(v) => v,
                Err(_) => continue,
            },
            Err(_) => continue,
        };
        let Some(list) = arts.get("artifacts").and_then(|a| a.as_array()) else {
            continue;
        };
        let mut names: Vec<String> = list
            .iter()
            .filter_map(|a| a.get("name").and_then(|n| n.as_str()).map(|s| s.to_string()))
            .filter(|n| {
                n.starts_with("mkxp-z.linux.")
                    && n.contains(".dev-")
                    && n.contains(want_arch)
            })
            .collect();
        // Ubuntu primero (compatible con más distribuciones), luego el resto.
        names.sort_by_key(|n| if n.contains(".ubuntu.") { 0 } else { 1 });
        if let Some(name) = names.into_iter().next() {
            let url = format!(
                "https://nightly.link/mkxp-z/mkxp-z/actions/runs/{}/{}.zip",
                run_id, name
            );
            return Some((url, name));
        }
    }
    None
}

/// Descarga una URL con reintentos ante errores de red o respuestas 404/5xx
/// temporales (los servidores de artefactos fallan a veces).
async fn get_bytes(
    client: &reqwest::Client,
    url: &str,
    what: &str,
) -> Result<Vec<u8>, String> {
    let mut last_err = String::new();
    for attempt in 1..=3u64 {
        match client.get(url).send().await {
            Ok(resp) if resp.status().is_success() => match resp.bytes().await {
                Ok(b) => return Ok(b.to_vec()),
                Err(e) => last_err = format!("Error leyendo la descarga: {}", e),
            },
            Ok(resp) => last_err = format!("El servidor respondió {}", resp.status()),
            Err(e) => last_err = format!("Error de red: {}", e),
        }
        if attempt < 3 {
            tokio::time::sleep(Duration::from_secs(attempt * 2)).await;
        }
    }
    Err(format!("No se pudo descargar {}: {}", what, last_err))
}

async fn install_mkxpz(runtimes_dir: &Path) -> Result<String, String> {
    let client = http_client()?;
    let mut urls: Vec<(String, String)> = Vec::new();
    if let Some((url, label)) = resolve_mkxpz_url(&client).await {
        urls.push((url, label));
    }
    if std::env::consts::ARCH == "x86_64"
        && !urls.iter().any(|(u, _)| u == MXKPZ_FALLBACK_URL)
    {
        urls.push((
            MXKPZ_FALLBACK_URL.to_string(),
            "mkxp-z (build oficial)".to_string(),
        ));
    }
    if urls.is_empty() {
        return Err(format!(
            "No hay build de mkxp-z para la arquitectura {}",
            std::env::consts::ARCH
        ));
    }

    let mut last_err = String::new();
    for (url, label) in urls {
        log::info!("Runtimes: descargando mkxp-z desde {}", url);
        match get_bytes(&client, &url, "mkxp-z").await {
            Ok(bytes) => {
                let tmp_zip = runtimes_dir.join("mkxp-z.zip.part");
                std::fs::write(&tmp_zip, &bytes)
                    .map_err(|e| format!("No se pudo guardar el ZIP: {}", e))?;
                let dest = runtimes_dir.join("mkxp-z");
                let result = extract_mkxpz_zip(&tmp_zip, &dest);
                let _ = std::fs::remove_file(&tmp_zip);
                match result {
                    Ok(()) => return Ok(format!("mkxp-z instalado ({})", label)),
                    Err(e) => {
                        last_err = e;
                        log::warn!("Runtimes: ZIP de mkxp-z inválido: {}", last_err);
                    }
                }
            }
            Err(e) => {
                last_err = e;
                log::warn!("Runtimes: {}", last_err);
            }
        }
    }
    Err(last_err)
}

/// Extrae el binario mkxp-z del ZIP descargado. Ignora `stdlib/`.
fn extract_mkxpz_zip(zip_path: &Path, dest_bin: &Path) -> Result<(), String> {
    use zip::ZipArchive;

    let file = std::fs::File::open(zip_path)
        .map_err(|e| format!("No se pudo abrir el ZIP de mkxp-z: {}", e))?;
    let mut archive =
        ZipArchive::new(file).map_err(|e| format!("ZIP de mkxp-z inválido: {}", e))?;

    let mut found = false;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("Error leyendo el ZIP: {}", e))?;
        let name = entry.name().replace('\\', "/");
        let clean = name.trim_start_matches("./");
        if clean.contains('/') || !clean.starts_with("mkxp-z") || clean.ends_with(".zip") {
            continue;
        }
        let mut data = Vec::new();
        entry
            .read_to_end(&mut data)
            .map_err(|e| format!("Error leyendo el binario: {}", e))?;
        if data.len() < 4 || &data[0..4] != b"\x7fELF" {
            return Err("El archivo descargado no es un binario Linux".to_string());
        }
        std::fs::write(dest_bin, &data)
            .map_err(|e| format!("No se pudo escribir mkxp-z: {}", e))?;
        make_executable(dest_bin);
        found = true;
        break;
    }

    if !found {
        return Err("El ZIP no contiene el binario mkxp-z".to_string());
    }
    Ok(())
}

async fn install_easyrpg(runtimes_dir: &Path) -> Result<String, String> {
    if std::env::consts::ARCH != "x86_64" {
        return Err("EasyRPG Player solo tiene AppImage x86_64".to_string());
    }
    let client = http_client()?;
    log::info!("Runtimes: descargando EasyRPG Player desde {}", EASYRPG_APPIMAGE_URL);
    let bytes = get_bytes(&client, EASYRPG_APPIMAGE_URL, "EasyRPG Player").await?;

    if bytes.len() < 4 || &bytes[0..4] != b"\x7fELF" {
        return Err("El archivo descargado no es un AppImage válido".to_string());
    }

    // El AppImage oficial necesita libpulsecommon en una subcarpeta; extraerlo
    // una vez y crear un lanzador con LD_LIBRARY_PATH correcto es más fiable
    // que ejecutarlo con FUSE.
    let tmp_img = runtimes_dir.join("easyrpg-player.AppImage.part");
    std::fs::write(&tmp_img, &bytes).map_err(|e| format!("No se pudo guardar: {}", e))?;
    make_executable(&tmp_img);

    let dir = runtimes_dir.to_path_buf();
    let img = tmp_img.clone();
    let extracted = tokio::task::spawn_blocking(move || -> Result<(), String> {
        let app_dir = dir.join("easyrpg");
        let squash = dir.join("squashfs-root");
        let _ = std::fs::remove_dir_all(&squash);
        let out = std::process::Command::new(&img)
            .arg("--appimage-extract")
            .current_dir(&dir)
            .output()
            .map_err(|e| format!("No se pudo extraer el AppImage: {}", e))?;
        if !out.status.success() || !squash.is_dir() {
            return Err("El AppImage no se pudo extraer".to_string());
        }
        let _ = std::fs::remove_dir_all(&app_dir);
        std::fs::rename(&squash, &app_dir)
            .map_err(|e| format!("No se pudo mover EasyRPG: {}", e))?;
        let wrapper = dir.join("easyrpg-player");
        let script = r#"#!/bin/sh
APPDIR="$(dirname "$(readlink -f "$0")")/easyrpg"
export LD_LIBRARY_PATH="$APPDIR/usr/lib64/pulseaudio:$APPDIR/usr/lib64:${LD_LIBRARY_PATH:-}"
exec "$APPDIR/AppRun" "$@"
"#;
        std::fs::write(&wrapper, script)
            .map_err(|e| format!("No se pudo crear el lanzador de EasyRPG: {}", e))?;
        Ok(())
    })
    .await
    .map_err(|_| "Error extrayendo EasyRPG".to_string())?;
    let _ = std::fs::remove_file(&tmp_img);
    extracted?;
    make_executable(&runtimes_dir.join("easyrpg-player"));
    Ok("EasyRPG Player instalado".to_string())
}

#[cfg(unix)]
fn make_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = std::fs::metadata(path) {
        let mut perms = meta.permissions();
        perms.set_mode(perms.mode() | 0o111);
        let _ = std::fs::set_permissions(path, perms);
    }
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::tempdir;

    #[test]
    fn test_status_detects_installed_binaries() {
        let dir = tempdir().unwrap();
        let st = status(dir.path());
        assert!(!st.mkxpz);
        assert!(!st.easyrpg);

        std::fs::write(dir.path().join("mkxp-z"), b"\x7fELF").unwrap();
        std::fs::write(dir.path().join("easyrpg-player.AppImage"), b"\x7fELF").unwrap();
        let st = status(dir.path());
        assert!(st.mkxpz);
        assert!(st.easyrpg);
    }

    #[test]
    fn test_extract_mkxpz_zip_writes_binary() {
        let dir = tempdir().unwrap();
        let zip_path = dir.path().join("mkxp.zip");
        {
            let file = std::fs::File::create(&zip_path).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let opts = zip::write::FileOptions::default();
            zip.start_file("stdlib/json.rb", opts).unwrap();
            zip.write_all(b"# stdlib").unwrap();
            zip.start_file("mkxp-z.x86_64", opts).unwrap();
            zip.write_all(b"\x7fELFfakebinary").unwrap();
            zip.finish().unwrap();
        }
        let dest = dir.path().join("mkxp-z");
        extract_mkxpz_zip(&zip_path, &dest).unwrap();
        assert!(dest.is_file());
        assert_eq!(std::fs::read(&dest).unwrap(), b"\x7fELFfakebinary");
        assert!(!dir.path().join("stdlib").exists());
    }

    #[test]
    fn test_extract_rejects_invalid_binary() {
        let dir = tempdir().unwrap();
        let zip_path = dir.path().join("bad.zip");
        {
            let file = std::fs::File::create(&zip_path).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            zip.start_file("mkxp-z.x86_64", zip::write::FileOptions::default()).unwrap();
            zip.write_all(b"<html>error</html>").unwrap();
            zip.finish().unwrap();
        }
        let dest = dir.path().join("mkxp-z");
        assert!(extract_mkxpz_zip(&zip_path, &dest).is_err());
        assert!(!dest.exists());
    }
}
