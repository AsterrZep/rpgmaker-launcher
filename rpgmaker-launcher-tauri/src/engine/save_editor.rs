// ============================================================
//  RPG Maker Launcher - Save Editor Engine
// ============================================================
// Motor de edición de partidas guardadas para RPG Maker.
// Soporta dos formatos principales:
//
// 1. RPG Maker MV/MZ:
//    - Archivos JSON comprimidos con zlib (nivel 1 en MZ)
//    - Compresión LZ-String en algunos juegos
//
// 2. RPG Maker XP/VX/VX Ace:
//    - Archivos binarios serializados en formato Ruby Marshal (v4.8)
//
// Este módulo proporciona:
// - Lectura/escritura de saves MV/MZ
// - Parseo de Ruby Marshal para XP/VX/VX Ace
// - Copias de seguridad automáticas
// - Edición de campos específicos (oro, items, variables, switches)
// ============================================================

use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::core::error::{AppError, AppResult};
use crate::core::models::save::{ActorInfo, SaveFileInfo, SaveFormat, SaveInfo};
use crate::core::ports::save_port::SavePort;

/// Editor de partidas guardadas
pub struct SaveEditor {
    backups_dir: Option<PathBuf>,
}

impl SaveEditor {
    /// Crea un nuevo editor de saves
    pub fn new(backups_dir: Option<PathBuf>) -> Self {
        Self { backups_dir }
    }

    /// Detecta el formato de un archivo de save
    pub fn detect_format(path: &Path) -> SaveFormat {
        let mut file = match File::open(path) {
            Ok(f) => f,
            Err(_) => return SaveFormat::Unknown,
        };

        let mut header = [0u8; 16];
        if file.read_exact(&mut header).is_err() {
            return SaveFormat::Unknown;
        }

        // MV/MZ: intentar descomprimir con zlib
        if header[0] == 0x78 && (header[1] == 0x01 || header[1] == 0x9C || header[1] == 0xDA) {
            return SaveFormat::MvMz;
        }

        // Ruby Marshal: cabecera 4.8 (0x04 0x08)
        if header[0] == 4 && header[1] == 8 {
            return SaveFormat::RubyMarshal;
        }

        SaveFormat::Unknown
    }

    /// Lee un save de RPG Maker MV/MZ
    ///
    /// Los saves de MV/MZ son JSON comprimidos con zlib.
    /// El nivel de compresión es 1 en MZ.
    ///
    /// # Arguments
    /// * `path` - Ruta al archivo de save
    ///
    /// # Returns
    /// Objeto JSON del save
    pub fn load_mv_mz_save(&self, path: &Path) -> AppResult<serde_json::Value> {
        let mut file = File::open(path)?;
        let mut raw = Vec::new();
        file.read_to_end(&mut raw)?;

        // Intentar descomprimir con zlib
        let json_str = if raw.len() >= 2 && raw[0] == 0x78 {
            let mut decoder = ZlibDecoder::new(&raw[..]);
            let mut decompressed = String::new();
            decoder.read_to_string(&mut decompressed)?;
            decompressed
        } else {
            // Por si algún juego lo guardó sin comprimir
            String::from_utf8(raw)?
        };

        let data: serde_json::Value = serde_json::from_str(&json_str)?;
        Ok(data)
    }

    /// Guarda un save de RPG Maker MV/MZ
    ///
    /// Serializa el objeto JSON y lo comprime con zlib antes de escribir.
    ///
    /// # Arguments
    /// * `path` - Ruta donde guardar el save
    /// * `data` - Objeto JSON a serializar
    ///
    /// # Errors
    /// Retorna error si no se puede comprimir o escribir el archivo
    pub fn save_mv_mz_save(&self, path: &Path, data: &serde_json::Value) -> AppResult<()> {
        // Crear backup antes de sobrescribir
        if let Some(ref backups_dir) = self.backups_dir {
            if path.exists() {
                self.create_backup(path, backups_dir)?;
            }
        }

        // Serializar a JSON
        let json_str = serde_json::to_string(data)?;

        // Comprimir con zlib
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(json_str.as_bytes())?;
        let compressed = encoder.finish()?;

        // Escribir de forma atómica
        let tmp_path = path.with_extension("tmp");
        {
            let mut file = File::create(&tmp_path)?;
            file.write_all(&compressed)?;
        }

        fs::rename(&tmp_path, path)?;
        Ok(())
    }

    /// Lee un save de RPG Maker XP/VX/VX Ace (Ruby Marshal)
    ///
    /// NOTA: Esta función devuelve los datos en bruto.
    /// Para una implementación completa, se necesita una librería
    /// de parseo de Ruby Marshal.
    ///
    /// # Arguments
    /// * `path` - Ruta al archivo de save
    ///
    /// # Returns
    /// Datos binarios del save (requiere parseo adicional)
    pub fn load_ruby_marshal_save(&self, path: &Path) -> AppResult<Vec<u8>> {
        let mut file = File::open(path)?;
        let mut data = Vec::new();
        file.read_to_end(&mut data)?;

        // Verificar cabecera Ruby Marshal 4.8
        if data.len() < 2 || data[0] != 4 || data[1] != 8 {
            return Err(AppError::RubyMarshalError(
                "Cabecera Ruby Marshal 4.8 no encontrada".into(),
            ));
        }

        // TODO: Implementar parseo completo de Ruby Marshal
        // Por ahora, devolver los datos en bruto
        Ok(data)
    }

    /// Obtiene información detallada de un save
    ///
    /// # Arguments
    /// * `path` - Ruta al archivo de save
    ///
    /// # Returns
    /// Información del save (resumen, oro, items, etc.)
    pub fn get_save_info(&self, path: &Path) -> AppResult<SaveInfo> {
        let format = Self::detect_format(path);

        match format {
            SaveFormat::MvMz => {
                let data = self.load_mv_mz_save(path)?;
                Ok(self.parse_mv_mz_info(&data, path))
            }
            SaveFormat::RubyMarshal => {
                // Por ahora, devolver información básica
                let metadata = fs::metadata(path)?;
                Ok(SaveInfo {
                    format: "Ruby Marshal".to_string(),
                    gold: 0,
                    items_count: 0,
                    weapons_count: 0,
                    armors_count: 0,
                    variables_count: 0,
                    switches_count: 0,
                    actors: Vec::new(),
                    size_bytes: metadata.len(),
                    last_modified: metadata
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_secs()),
                    items: serde_json::json!({}),
                    weapons: serde_json::json!({}),
                    armors: serde_json::json!({}),
                    variables: serde_json::json!({}),
                    switches: serde_json::json!({}),
                })
            }
            SaveFormat::Unknown => Err(AppError::SaveParseError(
                "Formato de save no reconocido".into(),
            )),
        }
    }

    /// Parsea la información de un save MV/MZ
    fn parse_mv_mz_info(&self, data: &serde_json::Value, path: &Path) -> SaveInfo {
        let party = data.get("party").cloned().unwrap_or(serde_json::json!({}));
        let gold = party.get("_gold").and_then(|g| g.as_u64()).unwrap_or(0);

        // Items (solo cantidades > 0)
        let items = party.get("_items").cloned().unwrap_or(serde_json::json!({}));
        let items_count = items
            .as_object()
            .map(|m| m.values().filter(|v| v.as_u64().unwrap_or(0) > 0).count())
            .unwrap_or(0);
        let items_map = filter_positive_map(&items);

        // Weapons
        let weapons = party.get("_weapons").cloned().unwrap_or(serde_json::json!({}));
        let weapons_count = weapons
            .as_object()
            .map(|m| m.values().filter(|v| v.as_u64().unwrap_or(0) > 0).count())
            .unwrap_or(0);
        let weapons_map = filter_positive_map(&weapons);

        // Armors
        let armors = party.get("_armors").cloned().unwrap_or(serde_json::json!({}));
        let armors_count = armors
            .as_object()
            .map(|m| m.values().filter(|v| v.as_u64().unwrap_or(0) > 0).count())
            .unwrap_or(0);
        let armors_map = filter_positive_map(&armors);

        // Variables (id -> valor no nulo y distinto de 0)
        let variables = data
            .get("variables")
            .and_then(|v| v.get("_data"))
            .cloned()
            .unwrap_or(serde_json::json!([]));
        let mut variables_map = serde_json::Map::new();
        let mut variables_count = 0usize;
        if let Some(arr) = variables.as_array() {
            for (idx, val) in arr.iter().enumerate() {
                if !val.is_null() && *val != serde_json::json!(0) {
                    variables_count += 1;
                    variables_map.insert(idx.to_string(), val.clone());
                }
            }
        }

        // Switches (solo los activos)
        let switches = data
            .get("switches")
            .and_then(|v| v.get("_data"))
            .cloned()
            .unwrap_or(serde_json::json!([]));
        let mut switches_map = serde_json::Map::new();
        let mut switches_count = 0usize;
        if let Some(arr) = switches.as_array() {
            for (idx, val) in arr.iter().enumerate() {
                if val.as_bool().unwrap_or(false) {
                    switches_count += 1;
                    switches_map.insert(idx.to_string(), serde_json::json!(true));
                }
            }
        }

        // Actors
        let actors_raw = data
            .get("actors")
            .and_then(|a| a.get("_data"))
            .cloned()
            .unwrap_or(serde_json::json!([]));
        let actors: Vec<ActorInfo> = actors_raw
            .as_array()
            .map(|a| {
                a.iter()
                    .enumerate()
                    .filter_map(|(idx, actor)| {
                        if let Some(name) = actor.get("_name").and_then(|n| n.as_str()) {
                            if !name.is_empty() {
                                return Some(ActorInfo {
                                    id: actor
                                        .get("_actorId")
                                        .and_then(|i| i.as_u64())
                                        .unwrap_or(idx as u64) as u32,
                                    name: name.to_string(),
                                    level: actor.get("_level").and_then(|l| l.as_u64()).unwrap_or(1) as u32,
                                    hp: actor.get("_hp").and_then(|h| h.as_u64()).unwrap_or(0) as u32,
                                    mp: actor.get("_mp").and_then(|m| m.as_u64()).unwrap_or(0) as u32,
                                });
                            }
                        }
                        None
                    })
                    .collect()
            })
            .unwrap_or_default();

        SaveInfo {
            format: "MV/MZ".to_string(),
            gold,
            items_count,
            weapons_count,
            armors_count,
            variables_count,
            switches_count,
            actors,
            size_bytes: fs::metadata(path).map(|m| m.len()).unwrap_or(0),
            last_modified: fs::metadata(path)
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs()),
            items: serde_json::Value::Object(items_map),
            weapons: serde_json::Value::Object(weapons_map),
            armors: serde_json::Value::Object(armors_map),
            variables: serde_json::Value::Object(variables_map),
            switches: serde_json::Value::Object(switches_map),
        }
    }

    /// Actualiza campos específicos de un save MV/MZ
    ///
    /// # Arguments
    /// * `path` - Ruta al archivo de save
    /// * `updates` - Mapa de actualizaciones a aplicar
    ///
    /// # Returns
    /// True si se actualizó correctamente
    pub fn update_save(
        &self,
        path: &Path,
        updates: &serde_json::Value,
    ) -> AppResult<bool> {
        let mut data = self.load_mv_mz_save(path)?;

        // Aplicar oro
        if let Some(gold) = updates.get("gold") {
            if let Some(party) = data.get_mut("party") {
                if let Some(obj) = party.as_object_mut() {
                    obj.insert("_gold".to_string(), gold.clone());
                }
            } else {
                // Crear party si no existe
                if let Some(obj) = data.as_object_mut() {
                    obj.insert("party".to_string(), serde_json::json!({"_gold": gold}));
                }
            }
        }

        // Aplicar items
        if let Some(items) = updates.get("items") {
            if let Some(party) = data.get_mut("party") {
                party
                    .as_object_mut()
                    .unwrap()
                    .insert("_items".to_string(), items.clone());
            }
        }

        // Aplicar weapons
        if let Some(weapons) = updates.get("weapons") {
            if let Some(party) = data.get_mut("party") {
                party
                    .as_object_mut()
                    .unwrap()
                    .insert("_weapons".to_string(), weapons.clone());
            }
        }

        // Aplicar armors
        if let Some(armors) = updates.get("armors") {
            if let Some(party) = data.get_mut("party") {
                party
                    .as_object_mut()
                    .unwrap()
                    .insert("_armors".to_string(), armors.clone());
            }
        }

        // Aplicar variables
        if let Some(variables) = updates.get("variables") {
            if let Some(vars_obj) = data.get_mut("variables") {
                if let Some(data_arr) = vars_obj.get_mut("_data") {
                    if let (Some(arr), Some(obj)) = (data_arr.as_array_mut(), variables.as_object()) {
                        for (key, value) in obj {
                            if let Ok(idx) = key.parse::<usize>() {
                                while arr.len() <= idx {
                                    arr.push(serde_json::json!(0));
                                }
                                arr[idx] = value.clone();
                            }
                        }
                    }
                }
            }
        }

        // Aplicar switches
        if let Some(switches) = updates.get("switches") {
            if let Some(sw_obj) = data.get_mut("switches") {
                if let Some(data_arr) = sw_obj.get_mut("_data") {
                    if let (Some(arr), Some(obj)) = (data_arr.as_array_mut(), switches.as_object()) {
                        for (key, value) in obj {
                            if let Ok(idx) = key.parse::<usize>() {
                                while arr.len() <= idx {
                                    arr.push(serde_json::json!(false));
                                }
                                arr[idx] = value.clone();
                            }
                        }
                    }
                }
            }
        }

        self.save_mv_mz_save(path, &data)?;
        Ok(true)
    }

    /// Crea una copia de seguridad de un save
    ///
    /// # Arguments
    /// * `path` - Ruta al archivo de save
    /// * `backups_dir` - Directorio de backups
    ///
    /// # Returns
    /// Ruta del backup creado
    fn create_backup(&self, path: &Path, backups_dir: &Path) -> AppResult<PathBuf> {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        let game_name = path
            .parent()
            .and_then(|p| p.parent())
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("unknown");

        let backup_dir = backups_dir
            .join(game_name)
            .join(format!("save-edit-{}", timestamp));

        fs::create_dir_all(&backup_dir)?;

        let backup_path = backup_dir.join(path.file_name().unwrap_or_default());
        fs::copy(path, &backup_path)?;

        log::info!("Backup creado: {:?}", backup_path);
        Ok(backup_path)
    }

    /// Obtiene la lista de saves en un directorio
    pub fn list_saves(saves_dir: &Path) -> AppResult<Vec<SaveFileInfo>> {
        let mut saves = Vec::new();

        if !saves_dir.exists() {
            return Ok(saves);
        }

        for entry in fs::read_dir(saves_dir)? {
            let entry = entry?;
            let path = entry.path();

            if path.is_file() {
                let metadata = fs::metadata(&path)?;
                let format = Self::detect_format(&path);
                let last_modified = metadata
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs());
                let mtime = last_modified.unwrap_or(0);
                let mtime_str = chrono::DateTime::from_timestamp(mtime as i64, 0)
                    .map(|dt| dt.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string())
                    .unwrap_or_default();

                saves.push(SaveFileInfo {
                    name: path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("unknown")
                        .to_string(),
                    path,
                    size_bytes: metadata.len(),
                    size_kb: (metadata.len() as f64 / 1024.0 * 10.0).round() / 10.0,
                    last_modified,
                    mtime,
                    mtime_str,
                    format,
                });
            }
        }

        // Ordenar por última modificación (más reciente primero)
        saves.sort_by_key(|s| std::cmp::Reverse(s.last_modified.unwrap_or(0)));

        Ok(saves)
    }
}

/// Filtra un mapa id->cantidad dejando solo cantidades > 0
fn filter_positive_map(value: &serde_json::Value) -> serde_json::Map<String, serde_json::Value> {
    let mut out = serde_json::Map::new();
    if let Some(obj) = value.as_object() {
        for (k, v) in obj {
            if v.as_u64().unwrap_or(0) > 0 {
                out.insert(k.clone(), v.clone());
            }
        }
    }
    out
}

impl SavePort for SaveEditor {
    fn detect_format(&self, path: &Path) -> SaveFormat {
        SaveEditor::detect_format(path)
    }

    fn list_saves(&self, saves_dir: &Path) -> AppResult<Vec<SaveFileInfo>> {
        SaveEditor::list_saves(saves_dir)
    }

    fn get_save_info(&self, path: &Path) -> AppResult<SaveInfo> {
        self.get_save_info(path)
    }

    fn update_save(&self, path: &Path, updates: &serde_json::Value) -> AppResult<bool> {
        self.update_save(path, updates)
    }

    fn load_mv_mz_save(&self, path: &Path) -> AppResult<serde_json::Value> {
        self.load_mv_mz_save(path)
    }

    fn save_mv_mz_save(&self, path: &Path, data: &serde_json::Value) -> AppResult<()> {
        self.save_mv_mz_save(path, data)
    }

    fn load_ruby_marshal_save(&self, path: &Path) -> AppResult<Vec<u8>> {
        self.load_ruby_marshal_save(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn create_test_mv_save() -> Vec<u8> {
        let data = serde_json::json!({
            "party": {
                "_gold": 12345,
                "_items": {"1": 5, "2": 3},
                "_weapons": {"1": 1},
                "_armors": {"1": 2}
            },
            "variables": {
                "_data": [null, 100, 200, null, true]
            },
            "switches": {
                "_data": [null, true, false, true]
            },
            "actors": {
                "_data": [
                    null,
                    {"_actorId": 1, "_name": "Hero", "_level": 10, "_hp": 100, "_mp": 50},
                    {"_actorId": 2, "_name": "Mage", "_level": 8, "_hp": 80, "_mp": 100}
                ]
            }
        });

        let json_str = serde_json::to_string(&data).unwrap();
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(json_str.as_bytes()).unwrap();
        encoder.finish().unwrap()
    }

    #[test]
    fn test_detect_format() {
        use tempfile::NamedTempFile;
        let mut temp = NamedTempFile::new().unwrap();
        let data = create_test_mv_save();
        temp.write_all(&data).unwrap();

        let path = temp.into_temp_path();
        let format = SaveEditor::detect_format(&path);
        assert_eq!(format, SaveFormat::MvMz);
    }

    #[test]
    fn test_load_mv_mz_save() {
        use tempfile::NamedTempFile;
        let mut temp = NamedTempFile::new().unwrap();
        let data = create_test_mv_save();
        temp.write_all(&data).unwrap();

        let path = temp.into_temp_path();
        let editor = SaveEditor::new(None);
        let save_data = editor.load_mv_mz_save(&path).unwrap();

        assert_eq!(save_data["party"]["_gold"], 12345);
    }

    #[test]
    fn test_get_save_info() {
        use tempfile::NamedTempFile;
        let mut temp = NamedTempFile::new().unwrap();
        let data = create_test_mv_save();
        temp.write_all(&data).unwrap();

        let path = temp.into_temp_path();
        let editor = SaveEditor::new(None);
        let info = editor.get_save_info(&path).unwrap();

        assert_eq!(info.gold, 12345);
        assert_eq!(info.items_count, 2);
        assert_eq!(info.actors.len(), 2);
        // Mapas completos para el editor
        assert_eq!(info.items["1"], 5);
        assert_eq!(info.items["2"], 3);
        assert_eq!(info.variables["1"], 100);
        assert_eq!(info.switches["1"], true);
    }

    #[test]
    fn test_update_save_roundtrip_with_backup() {
        let dir = tempfile::tempdir().unwrap();
        let save_dir = dir.path().join("game").join("save");
        std::fs::create_dir_all(&save_dir).unwrap();
        let path = save_dir.join("file1.rpgsave");

        std::fs::write(&path, create_test_mv_save()).unwrap();

        let backups = dir.path().join("backups");
        let editor = SaveEditor::new(Some(backups.clone()));
        let updates = serde_json::json!({
            "gold": 999,
            "items": {"3": 7},
            "variables": {"2": 42},
            "switches": {"2": true}
        });
        assert!(editor.update_save(&path, &updates).unwrap());

        let reloaded = editor.load_mv_mz_save(&path).unwrap();
        assert_eq!(reloaded["party"]["_gold"], 999);
        assert_eq!(reloaded["party"]["_items"]["3"], 7);
        assert_eq!(reloaded["variables"]["_data"][2], 42);
        assert_eq!(reloaded["switches"]["_data"][2], true);

        // Se creó una copia de seguridad automática
        let backup_root = backups.join("game");
        assert!(backup_root.is_dir());
        let count = std::fs::read_dir(&backup_root).unwrap().count();
        assert!(count >= 1);
    }

    #[test]
    fn test_list_saves_mtime_fields() {
        let dir = tempfile::tempdir().unwrap();
        let save_dir = dir.path();
        let mut temp = std::fs::File::create(save_dir.join("file1.rpgsave")).unwrap();
        temp.write_all(&create_test_mv_save()).unwrap();

        let saves = SaveEditor::list_saves(save_dir).unwrap();
        assert_eq!(saves.len(), 1);
        assert_eq!(saves[0].name, "file1.rpgsave");
        assert!(saves[0].size_kb > 0.0);
        assert!(saves[0].mtime > 0);
        assert!(!saves[0].mtime_str.is_empty());
    }
}
