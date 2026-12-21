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
use crate::engine::ruby_marshal::{self, Doc, Node, NodeId};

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
                let raw = fs::read(path)?;
                let doc = ruby_marshal::parse(&raw)
                    .map_err(AppError::RubyMarshalError)?;
                let metadata = fs::metadata(path)?;
                let mut info = self.parse_ruby_info(&doc);
                info.size_bytes = metadata.len();
                info.last_modified = metadata
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs());
                Ok(info)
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
        if Self::detect_format(path) == SaveFormat::RubyMarshal {
            return self.update_ruby_save(path, updates);
        }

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

    /// Resume un documento Ruby Marshal (XP/VX/VX Ace) en SaveInfo.
    fn parse_ruby_info(&self, doc: &Doc) -> SaveInfo {
        let party = doc.find_class("Game_Party");
        let gold = party.and_then(|p| doc.get_ivar(p, "gold"))
            .and_then(|v| doc.as_i64(v))
            .unwrap_or(0)
            .max(0) as u64;

        let stacks = |field: &str| -> serde_json::Value {
            party
                .map(|p| ruby_stacks(doc, p, field))
                .unwrap_or_else(|| serde_json::json!({}))
        };
        let items = stacks("items");
        let weapons = stacks("weapons");
        let armors = stacks("armors");

        let mut variables_map = serde_json::Map::new();
        let mut variables_count = 0usize;
        if let Some((_, vals)) = get_node_ints(doc, "Game_Variables") {
            for (idx, val) in vals.iter().enumerate().skip(1) {
                if *val != 0 {
                    variables_count += 1;
                    variables_map.insert(idx.to_string(), serde_json::json!(val));
                }
            }
        }

        let mut switches_map = serde_json::Map::new();
        let mut switches_count = 0usize;
        if let Some((_, vals)) = get_node_ints(doc, "Game_Switches") {
            for (idx, val) in vals.iter().enumerate().skip(1) {
                if *val != 0 {
                    switches_count += 1;
                    switches_map.insert(idx.to_string(), serde_json::json!(true));
                }
            }
        }

        let actors = ruby_actors(doc);

        SaveInfo {
            format: "Ruby Marshal".to_string(),
            gold,
            items_count: items.as_object().map(|m| m.len()).unwrap_or(0),
            weapons_count: weapons.as_object().map(|m| m.len()).unwrap_or(0),
            armors_count: armors.as_object().map(|m| m.len()).unwrap_or(0),
            variables_count,
            switches_count,
            actors,
            size_bytes: 0,
            last_modified: None,
            items,
            weapons,
            armors,
            variables: serde_json::Value::Object(variables_map),
            switches: serde_json::Value::Object(switches_map),
        }
    }

    /// Aplica cambios a un save Ruby Marshal y lo reescribe conservando el resto.
    fn update_ruby_save(
        &self,
        path: &Path,
        updates: &serde_json::Value,
    ) -> AppResult<bool> {
        let raw = fs::read(path)?;
        let mut doc = ruby_marshal::parse(&raw).map_err(AppError::RubyMarshalError)?;
        ruby_apply_updates(&mut doc, updates).map_err(AppError::RubyMarshalError)?;
        let bytes = ruby_marshal::dump(&doc).map_err(AppError::RubyMarshalError)?;

        if let Some(ref backups_dir) = self.backups_dir {
            if path.exists() {
                self.create_backup(path, backups_dir)?;
            }
        }

        let tmp_path = path.with_extension("tmp");
        {
            let mut file = File::create(&tmp_path)?;
            file.write_all(&bytes)?;
        }
        fs::rename(&tmp_path, path)?;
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

    /// Carpeta de partidas de un juego: usa `save/` si existe; si no, la raíz
    /// del juego (XP/VX/VX Ace guardan Save*.rxdata/rvdata/rvdata2 ahí).
    pub fn saves_dir_for_game(game_dir: &Path) -> PathBuf {
        let save_dir = game_dir.join("save");
        if save_dir.is_dir() {
            save_dir
        } else {
            game_dir.to_path_buf()
        }
    }

    /// Lista las partidas de un juego (MV/MZ en `save/`, nativos en la raíz).
    pub fn list_saves_for_game(game_dir: &Path) -> AppResult<Vec<SaveFileInfo>> {
        let save_dir = game_dir.join("save");
        if save_dir.is_dir() {
            return Self::list_saves(&save_dir);
        }
        let mut saves = Self::list_saves(game_dir)?;
        saves.retain(|s| s.format == SaveFormat::RubyMarshal);
        Ok(saves)
    }

    /// Resuelve la ruta de un archivo de partida dentro del juego.
    pub fn resolve_save_file(game_dir: &Path, save_name: &str) -> PathBuf {
        let in_save = game_dir.join("save").join(save_name);
        if in_save.exists() {
            in_save
        } else {
            game_dir.join(save_name)
        }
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

// ============================================================
//  Utilidades para partidas Ruby Marshal (XP/VX/VX Ace)
// ============================================================

/// Mapa id -> cantidad desde un Hash Ruby (p. ej. `@items` de Game_Party).
fn ruby_stacks(doc: &Doc, party: NodeId, field: &str) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    if let Some(hash_id) = doc.get_ivar(party, field) {
        if let Node::Hash(pairs) = doc.node(hash_id) {
            for (k, v) in pairs {
                if let (Some(id), Some(count)) = (doc.as_i64(*k), doc.as_i64(*v)) {
                    if id > 0 && count > 0 {
                        map.insert(id.to_string(), serde_json::json!(count));
                    }
                }
            }
        }
    }
    serde_json::Value::Object(map)
}

/// Valores enteros de `@data` en Game_Switches / Game_Variables.
/// Admite Array (formato normal) y UserDef Table.
fn get_node_ints(doc: &Doc, class: &str) -> Option<(NodeId, Vec<i64>)> {
    let obj = doc.find_class(class)?;
    let data = doc.get_ivar(obj, "data")?;
    match doc.node(data) {
        Node::Array(items) => {
            let vals = items
                .iter()
                .map(|id| match doc.node(*id) {
                    Node::Bool(b) => *b as i64,
                    Node::Fixnum(v) => *v,
                    _ => 0,
                })
                .collect();
            Some((data, vals))
        }
        Node::UserDef { class: c, data: bytes, .. } if c == "Table" => {
            ruby_marshal::decode_table(bytes).map(|vals| (data, vals))
        }
        _ => None,
    }
}

/// Escribe los valores enteros/booleanos de una Array o una Table.
fn set_node_ints(doc: &mut Doc, container: NodeId, values: Vec<i64>, is_bool: bool) -> bool {
    enum Kind {
        Array,
        Table,
        Other,
    }
    let kind = match doc.node(container) {
        Node::Array(_) => Kind::Array,
        Node::UserDef { class, .. } if class == "Table" => Kind::Table,
        _ => Kind::Other,
    };
    match kind {
        Kind::Array => {
            let mut ids = Vec::with_capacity(values.len());
            for v in values {
                let node = if is_bool {
                    Node::Bool(v != 0)
                } else {
                    Node::Fixnum(v)
                };
                ids.push(doc.add(node));
            }
            if let Node::Array(slot) = &mut doc.nodes[container] {
                *slot = ids;
            }
            true
        }
        Kind::Table => {
            let bytes = ruby_marshal::encode_table_1d(&values);
            if let Node::UserDef { data, .. } = &mut doc.nodes[container] {
                *data = bytes;
            }
            true
        }
        Kind::Other => false,
    }
}

/// Lista de actores con nombre, nivel, HP y MP de un save Ruby Marshal.
fn ruby_actors(doc: &Doc) -> Vec<ActorInfo> {
    let mut out: Vec<ActorInfo> = Vec::new();
    let push_actor = |actor_id: NodeId, fallback_id: u32, out: &mut Vec<ActorInfo>| {
        if !matches!(doc.node(actor_id), Node::Object { .. }) {
            return;
        }
        let id = doc
            .get_ivar(actor_id, "actor_id")
            .and_then(|v| doc.as_i64(v))
            .map(|v| v as u32)
            .unwrap_or(fallback_id);
        if id == 0 || out.iter().any(|a| a.id == id) {
            return;
        }
        let name = doc
            .get_ivar(actor_id, "name")
            .and_then(|v| doc.string_text(v))
            .unwrap_or_default();
        let int_ivar = |name: &str| -> u32 {
            doc.get_ivar(actor_id, name)
                .and_then(|v| doc.as_i64(v))
                .unwrap_or(0)
                .max(0) as u32
        };
        let mp = {
            let mp = doc
                .get_ivar(actor_id, "mp")
                .and_then(|v| doc.as_i64(v));
            match mp {
                Some(v) => v.max(0) as u32,
                None => int_ivar("sp"), // XP llama SP a los MP
            }
        };
        out.push(ActorInfo {
            id,
            name,
            level: int_ivar("level"),
            hp: int_ivar("hp"),
            mp,
        });
    };

    if let Some(ga) = doc.find_class("Game_Actors") {
        if let Some(data_id) = doc.get_ivar(ga, "data") {
            if let Node::Array(items) = doc.node(data_id) {
                for (idx, id) in items.iter().enumerate() {
                    push_actor(*id, idx as u32, &mut out);
                }
            }
        }
    }
    if let Some(party) = doc.find_class("Game_Party") {
        if let Some(actors_id) = doc.get_ivar(party, "actors") {
            if let Node::Array(items) = doc.node(actors_id) {
                for id in items {
                    push_actor(*id, 0, &mut out);
                }
            }
        }
    }
    out
}

/// Aplica los cambios del editor (oro, objetos, variables, switches) a un Doc.
fn ruby_apply_updates(doc: &mut Doc, updates: &serde_json::Value) -> Result<(), String> {
    // Oro
    if let Some(gold) = updates.get("gold") {
        let party = doc
            .find_class("Game_Party")
            .ok_or_else(|| "La partida no tiene Game_Party".to_string())?;
        if let Some(g) = gold.as_i64() {
            let node = doc.add(Node::Fixnum(g));
            doc.set_ivar(party, "gold", node);
        }
    }

    // Objetos, armas y armaduras (se reemplaza el Hash completo)
    for field in ["items", "weapons", "armors"] {
        if let Some(obj) = updates.get(field).and_then(|v| v.as_object()) {
            let party = doc
                .find_class("Game_Party")
                .ok_or_else(|| "La partida no tiene Game_Party".to_string())?;
            let mut pairs = Vec::new();
            for (k, v) in obj {
                let id: i64 = k
                    .parse()
                    .map_err(|_| format!("ID inválido en {}: {}", field, k))?;
                let count = v.as_i64().unwrap_or(0);
                if id > 0 && count > 0 {
                    let kn = doc.add(Node::Fixnum(id));
                    let vn = doc.add(Node::Fixnum(count));
                    pairs.push((kn, vn));
                }
            }
            let hash = doc.add(Node::Hash(pairs));
            doc.set_ivar(party, field, hash);
        }
    }

    // Variables
    if let Some(vars) = updates.get("variables").and_then(|v| v.as_object()) {
        let (container, mut values) = get_node_ints(doc, "Game_Variables")
            .ok_or_else(|| "La partida no tiene variables".to_string())?;
        for (k, v) in vars {
            let idx: usize = k
                .parse()
                .map_err(|_| format!("Índice de variable inválido: {}", k))?;
            let val = v
                .as_i64()
                .or_else(|| v.as_f64().map(|f| f as i64))
                .or_else(|| v.as_bool().map(|b| b as i64))
                .unwrap_or(0);
            if values.len() <= idx {
                values.resize(idx + 1, 0);
            }
            values[idx] = val;
        }
        if !set_node_ints(doc, container, values, false) {
            return Err("No se pudo escribir el formato de variables".into());
        }
    }

    // Switches
    if let Some(switches) = updates.get("switches").and_then(|v| v.as_object()) {
        let (container, mut values) = get_node_ints(doc, "Game_Switches")
            .ok_or_else(|| "La partida no tiene switches".to_string())?;
        for (k, v) in switches {
            let idx: usize = k
                .parse()
                .map_err(|_| format!("Índice de switch inválido: {}", k))?;
            let on = v.as_bool().unwrap_or_else(|| v.as_i64().unwrap_or(0) != 0);
            if values.len() <= idx {
                values.resize(idx + 1, 0);
            }
            values[idx] = if on { 1 } else { 0 };
        }
        if !set_node_ints(doc, container, values, true) {
            return Err("No se pudo escribir el formato de switches".into());
        }
    }

    Ok(())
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

    fn create_test_ruby_save() -> Vec<u8> {
        let mut doc = ruby_marshal::Doc::new();
        let frames = doc.add(Node::Fixnum(3600));
        doc.roots.push(frames);

        let k1 = doc.add(Node::Fixnum(1));
        let v1 = doc.add(Node::Fixnum(2));
        let items = doc.add(Node::Hash(vec![(k1, v1)]));
        let weapons = doc.add(Node::Hash(vec![]));
        let armors = doc.add(Node::Hash(vec![]));
        let gold = doc.add(Node::Fixnum(500));
        let party = doc.add(Node::Object {
            class: "Game_Party".into(),
            ivars: vec![
                ("@gold".into(), gold),
                ("@items".into(), items),
                ("@weapons".into(), weapons),
                ("@armors".into(), armors),
            ],
        });
        doc.roots.push(party);

        let f = doc.add(Node::Bool(false));
        let t = doc.add(Node::Bool(true));
        let sw_data = doc.add(Node::Array(vec![f, t, f]));
        let switches = doc.add(Node::Object {
            class: "Game_Switches".into(),
            ivars: vec![("@data".into(), sw_data)],
        });
        doc.roots.push(switches);

        let v0 = doc.add(Node::Fixnum(0));
        let v42 = doc.add(Node::Fixnum(42));
        let var_data = doc.add(Node::Array(vec![v0, v42, v0]));
        let variables = doc.add(Node::Object {
            class: "Game_Variables".into(),
            ivars: vec![("@data".into(), var_data)],
        });
        doc.roots.push(variables);

        let nil = doc.add(Node::Nil);
        let hero_name = doc.add(Node::String {
            bytes: b"Hero".to_vec(),
            ivars: vec![],
        });
        let aid = doc.add(Node::Fixnum(1));
        let lvl = doc.add(Node::Fixnum(5));
        let hp = doc.add(Node::Fixnum(100));
        let mp = doc.add(Node::Fixnum(20));
        let actor = doc.add(Node::Object {
            class: "Game_Actor".into(),
            ivars: vec![
                ("@actor_id".into(), aid),
                ("@name".into(), hero_name),
                ("@level".into(), lvl),
                ("@hp".into(), hp),
                ("@mp".into(), mp),
            ],
        });
        let actors_data = doc.add(Node::Array(vec![nil, actor]));
        let actors = doc.add(Node::Object {
            class: "Game_Actors".into(),
            ivars: vec![("@data".into(), actors_data)],
        });
        doc.roots.push(actors);

        ruby_marshal::dump(&doc).unwrap()
    }

    #[test]
    fn test_ruby_marshal_info_and_update() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Save01.rvdata2");
        std::fs::write(&path, create_test_ruby_save()).unwrap();

        let editor = SaveEditor::new(Some(dir.path().join("backups")));
        let info = editor.get_save_info(&path).unwrap();
        assert_eq!(info.format, "Ruby Marshal");
        assert_eq!(info.gold, 500);
        assert_eq!(info.items["1"], 2);
        assert_eq!(info.variables["1"], 42);
        assert_eq!(info.switches["1"], true);
        assert_eq!(info.actors.len(), 1);
        assert_eq!(info.actors[0].name, "Hero");
        assert_eq!(info.actors[0].level, 5);
        assert_eq!(info.actors[0].hp, 100);
        assert_eq!(info.actors[0].mp, 20);

        let updates = serde_json::json!({
            "gold": 999,
            "items": {"3": 7},
            "variables": {"2": 77},
            "switches": {"2": true}
        });
        assert!(editor.update_save(&path, &updates).unwrap());

        let info2 = editor.get_save_info(&path).unwrap();
        assert_eq!(info2.gold, 999);
        assert_eq!(info2.items["3"], 7);
        assert!(info2.items.get("1").is_none());
        assert_eq!(info2.variables["1"], 42);
        assert_eq!(info2.variables["2"], 77);
        assert_eq!(info2.switches["1"], true);
        assert_eq!(info2.switches["2"], true);
        assert_eq!(info2.actors[0].name, "Hero");

        // Se creó backup y se preservaron los demás flujos
        assert!(dir.path().join("backups").is_dir());
        let raw2 = std::fs::read(&path).unwrap();
        let doc2 = ruby_marshal::parse(&raw2).unwrap();
        assert_eq!(doc2.as_i64(doc2.roots[0]), Some(3600));
    }

    #[test]
    fn test_ruby_marshal_table_variables() {
        let mut doc = ruby_marshal::Doc::new();
        let table = doc.add(Node::UserDef {
            class: "Table".into(),
            data: ruby_marshal::encode_table_1d(&[0, 5, 0]),
            ivars: vec![],
        });
        let vars = doc.add(Node::Object {
            class: "Game_Variables".into(),
            ivars: vec![("@data".into(), table)],
        });
        doc.roots.push(vars);

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Save1.rxdata");
        std::fs::write(&path, ruby_marshal::dump(&doc).unwrap()).unwrap();
        let editor = SaveEditor::new(None);

        let info = editor.get_save_info(&path).unwrap();
        assert_eq!(info.variables["1"], 5);

        let updates = serde_json::json!({"variables": {"1": 9, "2": 300}});
        assert!(editor.update_save(&path, &updates).unwrap());
        let info2 = editor.get_save_info(&path).unwrap();
        assert_eq!(info2.variables["1"], 9);
        assert_eq!(info2.variables["2"], 300);
    }

    #[test]
    fn test_list_saves_for_native_game_root() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Save01.rxdata"), create_test_ruby_save()).unwrap();
        std::fs::write(dir.path().join("Game.exe"), b"MZ").unwrap();
        std::fs::create_dir_all(dir.path().join("Data")).unwrap();

        let saves = SaveEditor::list_saves_for_game(dir.path()).unwrap();
        assert_eq!(saves.len(), 1);
        assert_eq!(saves[0].name, "Save01.rxdata");
        let resolved = SaveEditor::resolve_save_file(dir.path(), "Save01.rxdata");
        assert_eq!(resolved, dir.path().join("Save01.rxdata"));
    }
}
