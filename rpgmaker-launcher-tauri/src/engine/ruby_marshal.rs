// ============================================================
//  RPG Maker Launcher - Ruby Marshal 4.8 (lectura/escritura)
// ============================================================
// Las partidas de RPG Maker XP/VX/VX Ace son flujos Marshal
// concatenados. Este módulo los lee a un árbol en arena
// (NodeId) y los vuelve a escribir preservando objetos
// compartidos (enlaces '@'), símbolos (';') y datos desconocidos
// como UserDef ('u', p. ej. Table).
// ============================================================

pub type NodeId = usize;

/// Nodo del grafo Marshal.
#[derive(Debug, Clone)]
pub enum Node {
    Nil,
    Bool(bool),
    Fixnum(i64),
    /// Texto ASCII original del float (se conserva tal cual).
    Float(String),
    Symbol(String),
    String {
        bytes: Vec<u8>,
        ivars: Vec<(String, NodeId)>,
    },
    Array(Vec<NodeId>),
    Hash(Vec<(NodeId, NodeId)>),
    Object {
        class: String,
        ivars: Vec<(String, NodeId)>,
    },
    /// Clase con `_dump`/`_load` (por ejemplo `Table`).
    UserDef {
        class: String,
        data: Vec<u8>,
        ivars: Vec<(String, NodeId)>,
    },
    /// Clase con `marshal_dump`/`marshal_load`.
    UserMarshal {
        class: String,
        data: NodeId,
    },
    Struct {
        class: String,
        ivars: Vec<(String, NodeId)>,
    },
}

/// Documento Marshal: arena de nodos y una raíz por cada flujo.
#[derive(Debug, Clone)]
pub struct Doc {
    pub nodes: Vec<Node>,
    pub roots: Vec<NodeId>,
}

impl Doc {
    pub fn new() -> Self {
        Self {
            nodes: Vec::new(),
            roots: Vec::new(),
        }
    }

    pub fn add(&mut self, node: Node) -> NodeId {
        let id = self.nodes.len();
        self.nodes.push(node);
        id
    }

    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id]
    }

    /// Busca el primer objeto (o UserDef) con esa clase.
    pub fn find_class(&self, class: &str) -> Option<NodeId> {
        self.nodes.iter().enumerate().find_map(|(id, n)| match n {
            Node::Object { class: c, .. } | Node::UserDef { class: c, .. } if c == class => {
                Some(id)
            }
            _ => None,
        })
    }

    /// Lee una variable de instancia aceptando el nombre con o sin `@`.
    pub fn get_ivar(&self, obj: NodeId, name: &str) -> Option<NodeId> {
        let ivars = match &self.nodes[obj] {
            Node::Object { ivars, .. }
            | Node::Struct { ivars, .. }
            | Node::UserDef { ivars, .. } => ivars,
            _ => return None,
        };
        let with_at = format!("@{}", name);
        ivars
            .iter()
            .find(|(k, _)| k == name || k == &with_at)
            .map(|(_, v)| *v)
    }

    /// Fija una variable de instancia (crea `@name` si no existe).
    pub fn set_ivar(&mut self, obj: NodeId, name: &str, value: NodeId) -> bool {
        let ivars = match &mut self.nodes[obj] {
            Node::Object { ivars, .. }
            | Node::Struct { ivars, .. }
            | Node::UserDef { ivars, .. } => ivars,
            _ => return false,
        };
        let with_at = format!("@{}", name);
        if let Some((_, v)) = ivars
            .iter_mut()
            .find(|(k, _)| k == name || k == &with_at)
        {
            *v = value;
            return true;
        }
        ivars.push((with_at, value));
        true
    }

    /// Texto UTF-8 (o latin-1 aproximado) de un nodo String.
    pub fn string_text(&self, id: NodeId) -> Option<String> {
        match &self.nodes[id] {
            Node::String { bytes, .. } => Some(String::from_utf8_lossy(bytes).to_string()),
            Node::Symbol(s) => Some(s.clone()),
            _ => None,
        }
    }

    pub fn as_i64(&self, id: NodeId) -> Option<i64> {
        match &self.nodes[id] {
            Node::Fixnum(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_bool(&self, id: NodeId) -> Option<bool> {
        match &self.nodes[id] {
            Node::Bool(b) => Some(*b),
            Node::Fixnum(v) => Some(*v != 0),
            _ => None,
        }
    }
}

impl Default for Doc {
    fn default() -> Self {
        Self::new()
    }
}

// ============================================================
//  Lectura
// ============================================================

pub fn parse(data: &[u8]) -> Result<Doc, String> {
    if data.is_empty() {
        return Err("archivo vacío".into());
    }
    let mut doc = Doc::new();
    let mut pos = 0usize;
    while pos < data.len() {
        if pos + 2 > data.len() || data[pos] != 4 || data[pos + 1] != 8 {
            return Err(format!(
                "cabecera Ruby Marshal 4.8 inválida en el byte {}",
                pos
            ));
        }
        pos += 2;
        let (root, new_pos) = {
            let mut p = StreamParser {
                data,
                pos,
                objects: Vec::new(),
                symbols: Vec::new(),
                nodes: &mut doc.nodes,
            };
            let root = p.read_value()?;
            (root, p.pos)
        };
        doc.roots.push(root);
        pos = new_pos;
    }
    Ok(doc)
}

struct StreamParser<'a, 'b> {
    data: &'a [u8],
    pos: usize,
    objects: Vec<NodeId>,
    symbols: Vec<String>,
    nodes: &'b mut Vec<Node>,
}

impl<'a, 'b> StreamParser<'a, 'b> {
    fn byte(&mut self) -> Result<u8, String> {
        let b = *self
            .data
            .get(self.pos)
            .ok_or_else(|| "fin de archivo inesperado".to_string())?;
        self.pos += 1;
        Ok(b)
    }

    fn read_bytes_raw(&mut self, len: usize) -> Result<Vec<u8>, String> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or_else(|| "longitud inválida".to_string())?;
        if end > self.data.len() {
            return Err("fin de archivo inesperado".into());
        }
        let out = self.data[self.pos..end].to_vec();
        self.pos = end;
        Ok(out)
    }

    fn read_long(&mut self) -> Result<i64, String> {
        let c = self.byte()? as i8;
        if c == 0 {
            return Ok(0);
        }
        if c > 0 {
            if c > 4 {
                return Ok(c as i64 - 5);
            }
            let n = c as usize;
            let bytes = self.read_bytes_raw(n)?;
            let mut x: u64 = 0;
            for (i, b) in bytes.iter().enumerate() {
                x |= (*b as u64) << (8 * i);
            }
            return Ok(x as i64);
        }
        if c > -5 {
            // -4..-1
            let n = (-c) as usize;
            let bytes = self.read_bytes_raw(n)?;
            let mut x: i64 = -1;
            for (i, b) in bytes.iter().enumerate() {
                x &= !((0xffi64) << (8 * i));
                x |= (*b as i64) << (8 * i);
            }
            return Ok(x);
        }
        // -128..-5
        Ok(c as i64 + 5)
    }

    fn read_bytes(&mut self) -> Result<Vec<u8>, String> {
        let len = self.read_long()?;
        if len < 0 {
            return Err("longitud negativa".into());
        }
        if len > (self.data.len() - self.pos) as i64 {
            return Err("longitud fuera de rango".into());
        }
        self.read_bytes_raw(len as usize)
    }

    fn push(&mut self, node: Node) -> NodeId {
        let id = self.nodes.len();
        self.nodes.push(node);
        id
    }

    fn push_reg(&mut self, node: Node) -> NodeId {
        let id = self.push(node);
        self.objects.push(id);
        id
    }

    fn symbol_body(&mut self) -> Result<String, String> {
        let bytes = self.read_bytes()?;
        let name = String::from_utf8_lossy(&bytes).to_string();
        self.symbols.push(name.clone());
        Ok(name)
    }

    /// Lee un símbolo que aparece como nombre (clase, ivar, etc.).
    fn read_symbol(&mut self) -> Result<String, String> {
        let mut has_ivars = false;
        loop {
            match self.byte()? {
                b'I' => has_ivars = true,
                b':' => {
                    let name = self.symbol_body()?;
                    if has_ivars {
                        self.skip_symbol_ivars()?;
                    }
                    return Ok(name);
                }
                b';' => {
                    if has_ivars {
                        return Err("enlace de símbolo con ivars".into());
                    }
                    let idx = self.read_long()?;
                    return self
                        .symbols
                        .get(idx as usize)
                        .cloned()
                        .ok_or_else(|| format!("enlace de símbolo inválido: {}", idx));
                }
                other => {
                    return Err(format!(
                        "se esperaba símbolo pero hay 0x{:02x} en byte {}",
                        other, self.pos
                    ))
                }
            }
        }
    }

    fn skip_symbol_ivars(&mut self) -> Result<(), String> {
        let n = self.read_long()?;
        for _ in 0..n.max(0) {
            let _key = self.read_symbol()?;
            let _val = self.read_value()?;
        }
        Ok(())
    }

    fn read_value(&mut self) -> Result<NodeId, String> {
        let tag = self.byte()?;
        match tag {
            b'0' => Ok(self.push(Node::Nil)),
            b'T' => Ok(self.push(Node::Bool(true))),
            b'F' => Ok(self.push(Node::Bool(false))),
            b'i' => {
                let v = self.read_long()?;
                Ok(self.push(Node::Fixnum(v)))
            }
            b'f' => {
                let bytes = self.read_bytes()?;
                let text = String::from_utf8_lossy(&bytes).to_string();
                Ok(self.push_reg(Node::Float(text)))
            }
            b':' => {
                let name = self.symbol_body()?;
                Ok(self.push(Node::Symbol(name)))
            }
            b';' => {
                let idx = self.read_long()?;
                let name = self
                    .symbols
                    .get(idx as usize)
                    .cloned()
                    .ok_or_else(|| format!("enlace de símbolo inválido: {}", idx))?;
                Ok(self.push(Node::Symbol(name)))
            }
            b'@' => {
                let idx = self.read_long()?;
                self.objects
                    .get(idx as usize)
                    .copied()
                    .ok_or_else(|| format!("enlace de objeto inválido: {}", idx))
            }
            b'"' => {
                let bytes = self.read_bytes()?;
                Ok(self.push_reg(Node::String {
                    bytes,
                    ivars: Vec::new(),
                }))
            }
            b'I' => {
                let id = self.read_value()?;
                let n = self.read_long()?;
                for _ in 0..n.max(0) {
                    let key = self.read_symbol()?;
                    let val = self.read_value()?;
                    self.attach_ivar(id, key, val);
                }
                Ok(id)
            }
            b'[' => {
                let len = self.read_long()?;
                if len < 0 {
                    return Err("array con longitud negativa".into());
                }
                let id = self.push_reg(Node::Array(Vec::new()));
                let mut items = Vec::with_capacity(len as usize);
                for _ in 0..len {
                    items.push(self.read_value()?);
                }
                self.nodes[id] = Node::Array(items);
                Ok(id)
            }
            b'{' => {
                let len = self.read_long()?;
                if len < 0 {
                    return Err("hash con longitud negativa".into());
                }
                let id = self.push_reg(Node::Hash(Vec::new()));
                let mut pairs = Vec::with_capacity(len as usize);
                for _ in 0..len {
                    let k = self.read_value()?;
                    let v = self.read_value()?;
                    pairs.push((k, v));
                }
                self.nodes[id] = Node::Hash(pairs);
                Ok(id)
            }
            b'o' => {
                let class = self.read_symbol()?;
                let n = self.read_long()?;
                let id = self.push_reg(Node::Object {
                    class,
                    ivars: Vec::new(),
                });
                let mut ivars = Vec::new();
                for _ in 0..n.max(0) {
                    let key = self.read_symbol()?;
                    let val = self.read_value()?;
                    ivars.push((key, val));
                }
                if let Node::Object { ivars: slot, .. } = &mut self.nodes[id] {
                    *slot = ivars;
                }
                Ok(id)
            }
            b'S' => {
                let class = self.read_symbol()?;
                let n = self.read_long()?;
                let id = self.push_reg(Node::Struct {
                    class,
                    ivars: Vec::new(),
                });
                let mut ivars = Vec::new();
                for _ in 0..n.max(0) {
                    let key = self.read_symbol()?;
                    let val = self.read_value()?;
                    ivars.push((key, val));
                }
                if let Node::Struct { ivars: slot, .. } = &mut self.nodes[id] {
                    *slot = ivars;
                }
                Ok(id)
            }
            b'u' => {
                let class = self.read_symbol()?;
                let data = self.read_bytes()?;
                Ok(self.push_reg(Node::UserDef {
                    class,
                    data,
                    ivars: Vec::new(),
                }))
            }
            b'U' => {
                let class = self.read_symbol()?;
                let id = self.push_reg(Node::UserMarshal { class, data: 0 });
                let data = self.read_value()?;
                if let Node::UserMarshal { data: slot, .. } = &mut self.nodes[id] {
                    *slot = data;
                }
                Ok(id)
            }
            other => Err(format!(
                "tipo Ruby Marshal no soportado 0x{:02x} en byte {}",
                other, self.pos
            )),
        }
    }

    fn attach_ivar(&mut self, id: NodeId, key: String, val: NodeId) {
        match &mut self.nodes[id] {
            Node::String { ivars, .. }
            | Node::Object { ivars, .. }
            | Node::Struct { ivars, .. }
            | Node::UserDef { ivars, .. } => ivars.push((key, val)),
            // banderas como :K en Hash o ivars de símbolos: se ignoran
            _ => {}
        }
    }
}

// ============================================================
//  Escritura
// ============================================================

pub fn dump(doc: &Doc) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    for &root in &doc.roots {
        let mut w = StreamWriter {
            out: Vec::new(),
            objects: std::collections::HashMap::new(),
            symbols: std::collections::HashMap::new(),
        };
        w.out.extend_from_slice(&[4, 8]);
        w.write_value(doc, root)?;
        out.extend_from_slice(&w.out);
    }
    Ok(out)
}

struct StreamWriter {
    out: Vec<u8>,
    objects: std::collections::HashMap<NodeId, usize>,
    symbols: std::collections::HashMap<String, usize>,
}

impl StreamWriter {
    fn write_long(&mut self, x: i64) {
        if x == 0 {
            self.out.push(0);
        } else if x > 0 && x <= 122 {
            self.out.push((x + 5) as u8);
        } else if x < 0 && x >= -123 {
            self.out.push((x - 5) as i8 as u8);
        } else {
            let mut buf = [0u8; 8];
            for (i, b) in buf.iter_mut().enumerate() {
                *b = ((x >> (8 * i)) & 0xff) as u8;
            }
            let fill: u8 = if x < 0 { 0xff } else { 0x00 };
            let mut len = buf.len();
            while len > 1 && buf[len - 1] == fill {
                len -= 1;
            }
            if x < 0 {
                self.out.push((-(len as i8)) as u8);
            } else {
                self.out.push(len as u8);
            }
            self.out.extend_from_slice(&buf[..len]);
        }
    }

    fn write_bytes_raw(&mut self, bytes: &[u8]) {
        self.write_long(bytes.len() as i64);
        self.out.extend_from_slice(bytes);
    }

    fn write_symbol(&mut self, name: &str) {
        if let Some(&idx) = self.symbols.get(name) {
            self.out.push(b';');
            self.write_long(idx as i64);
        } else {
            let idx = self.symbols.len();
            self.symbols.insert(name.to_string(), idx);
            self.out.push(b':');
            self.write_bytes_raw(name.as_bytes());
        }
    }

    fn write_ivars(&mut self, doc: &Doc, ivars: &[(String, NodeId)]) -> Result<(), String> {
        self.write_long(ivars.len() as i64);
        for (key, val) in ivars {
            self.write_symbol(key);
            self.write_value(doc, *val)?;
        }
        Ok(())
    }

    /// Devuelve true si el nodo ya estaba registrado (y emite el enlace).
    fn link_or_register(&mut self, id: NodeId) -> bool {
        if let Some(&idx) = self.objects.get(&id) {
            self.out.push(b'@');
            self.write_long(idx as i64);
            true
        } else {
            let idx = self.objects.len();
            self.objects.insert(id, idx);
            false
        }
    }

    fn write_value(&mut self, doc: &Doc, id: NodeId) -> Result<(), String> {
        match doc.node(id) {
            Node::Nil => self.out.push(b'0'),
            Node::Bool(true) => self.out.push(b'T'),
            Node::Bool(false) => self.out.push(b'F'),
            Node::Fixnum(v) => {
                self.out.push(b'i');
                self.write_long(*v);
            }
            Node::Symbol(name) => self.write_symbol(name),
            Node::Float(text) => {
                if self.link_or_register(id) {
                    return Ok(());
                }
                self.out.push(b'f');
                self.write_bytes_raw(text.as_bytes());
            }
            Node::String { bytes, ivars } => {
                if self.link_or_register(id) {
                    return Ok(());
                }
                if !ivars.is_empty() {
                    self.out.push(b'I');
                }
                self.out.push(b'"');
                self.write_bytes_raw(bytes);
                if !ivars.is_empty() {
                    self.write_ivars(doc, ivars)?;
                }
            }
            Node::Array(items) => {
                if self.link_or_register(id) {
                    return Ok(());
                }
                self.out.push(b'[');
                self.write_long(items.len() as i64);
                for child in items {
                    self.write_value(doc, *child)?;
                }
            }
            Node::Hash(pairs) => {
                if self.link_or_register(id) {
                    return Ok(());
                }
                self.out.push(b'{');
                self.write_long(pairs.len() as i64);
                for (k, v) in pairs {
                    self.write_value(doc, *k)?;
                    self.write_value(doc, *v)?;
                }
            }
            Node::Object { class, ivars } => {
                if self.link_or_register(id) {
                    return Ok(());
                }
                self.out.push(b'o');
                self.write_symbol(class);
                self.write_ivars(doc, ivars)?;
            }
            Node::Struct { class, ivars } => {
                if self.link_or_register(id) {
                    return Ok(());
                }
                self.out.push(b'S');
                self.write_symbol(class);
                self.write_ivars(doc, ivars)?;
            }
            Node::UserDef { class, data, ivars } => {
                if self.link_or_register(id) {
                    return Ok(());
                }
                if !ivars.is_empty() {
                    self.out.push(b'I');
                }
                self.out.push(b'u');
                self.write_symbol(class);
                self.write_bytes_raw(data);
                if !ivars.is_empty() {
                    self.write_ivars(doc, ivars)?;
                }
            }
            Node::UserMarshal { class, data } => {
                if self.link_or_register(id) {
                    return Ok(());
                }
                self.out.push(b'U');
                self.write_symbol(class);
                self.write_value(doc, *data)?;
            }
        }
        Ok(())
    }
}

// ============================================================
//  Tabla RGSS (UserDef "Table": 5 u32 + int16 LE)
// ============================================================

/// Decodifica los valores de una Table RGSS desde sus bytes `_dump`.
pub fn decode_table(data: &[u8]) -> Option<Vec<i64>> {
    if data.len() < 20 {
        return None;
    }
    let u32_at = |off: usize| -> u32 {
        u32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]])
    };
    let dim = u32_at(0);
    let xsize = u32_at(4);
    let ysize = u32_at(8);
    let zsize = u32_at(12);
    let items = u32_at(16) as usize;
    if dim == 0 || dim > 3 {
        return None;
    }
    let expected = (xsize as usize)
        .checked_mul(ysize as usize)?
        .checked_mul(zsize as usize)?;
    if items != expected {
        return None;
    }
    if data.len() < 20 + items * 2 {
        return None;
    }
    let mut out = Vec::with_capacity(items);
    for i in 0..items {
        let off = 20 + i * 2;
        let v = i16::from_le_bytes([data[off], data[off + 1]]);
        out.push(v as i64);
    }
    Some(out)
}

/// Codifica una Table RGSS 1D (xsize = n, ysize = zsize = 1).
pub fn encode_table_1d(values: &[i64]) -> Vec<u8> {
    let n = values.len() as u32;
    let mut out = Vec::with_capacity(20 + values.len() * 2);
    out.extend_from_slice(&1u32.to_le_bytes()); // dim
    out.extend_from_slice(&n.to_le_bytes()); // xsize
    out.extend_from_slice(&1u32.to_le_bytes()); // ysize
    out.extend_from_slice(&1u32.to_le_bytes()); // zsize
    out.extend_from_slice(&n.to_le_bytes()); // items
    for &v in values {
        let v = v.clamp(i16::MIN as i64, i16::MAX as i64) as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixnum(n: i64) -> Vec<u8> {
        let doc = Doc {
            nodes: vec![Node::Fixnum(n)],
            roots: vec![0],
        };
        dump(&doc).unwrap()
    }

    #[test]
    fn test_long_roundtrip_edge_values() {
        for v in [0i64, 1, 122, 123, 255, 256, 65535, 1_000_000, -1, -123, -124, -300, -70000] {
            let bytes = fixnum(v);
            assert_eq!(&bytes[..2], &[4, 8]);
            let doc = parse(&bytes).unwrap();
            assert_eq!(doc.as_i64(doc.roots[0]), Some(v), "valor {}", v);
        }
        assert_eq!(fixnum(123), vec![4, 8, b'i', 1, 123]);
        assert_eq!(fixnum(-124), vec![4, 8, b'i', 0xff, 0x84]);
        assert_eq!(fixnum(0), vec![4, 8, b'i', 0]);
    }

    #[test]
    fn test_string_encoding_ivar_exact_bytes() {
        // I"Hola\x06:\x06ET (Ruby 1.9: String UTF-8 con ivar :E => true)
        let raw = vec![
            4, 8, b'I', b'"', 0x09, b'H', b'o', b'l', b'a', 0x06, b':', 0x06, b'E', b'T',
        ];
        let doc = parse(&raw).unwrap();
        match doc.node(doc.roots[0]) {
            Node::String { bytes, ivars } => {
                assert_eq!(bytes, b"Hola");
                assert_eq!(ivars.len(), 1);
                assert_eq!(ivars[0].0, "E");
                assert!(matches!(doc.node(ivars[0].1), Node::Bool(true)));
            }
            other => panic!("nodo inesperado: {:?}", other),
        }
        assert_eq!(dump(&doc).unwrap(), raw);
    }

    #[test]
    fn test_symbol_links_and_object_links() {
        // [:hello, :hello] del documento de Ruby
        let raw = vec![4, 8, b'[', 0x07, b':', 0x0a, b'h', b'e', b'l', b'l', b'o', b';', 0x00];
        let doc = parse(&raw).unwrap();
        let items = match doc.node(doc.roots[0]) {
            Node::Array(a) => a.clone(),
            _ => panic!(),
        };
        assert!(matches!(doc.node(items[0]), Node::Symbol(s) if s == "hello"));
        assert!(matches!(doc.node(items[1]), Node::Symbol(s) if s == "hello"));
        let out = dump(&doc).unwrap();
        let doc2 = parse(&out).unwrap();
        assert_eq!(doc2.nodes.len(), doc.nodes.len());
    }

    #[test]
    fn test_object_link_shared_node_roundtrip() {
        let mut doc = Doc::new();
        let hash = doc.add(Node::Hash(vec![]));
        let one = doc.add(Node::Fixnum(1));
        let five = doc.add(Node::Fixnum(5));
        doc.nodes[hash] = Node::Hash(vec![(one, five)]);
        let pair = doc.add(Node::Array(vec![hash, hash]));
        doc.roots.push(pair);

        let bytes = dump(&doc).unwrap();
        // El segundo elemento debe ser un enlace '@' al hash
        assert!(bytes.contains(&b'@'));
        let parsed = parse(&bytes).unwrap();
        let root_items = match parsed.node(parsed.roots[0]) {
            Node::Array(a) => a.clone(),
            _ => panic!(),
        };
        assert_eq!(root_items[0], root_items[1]);
        // Re-serializar mantiene el enlace
        let bytes2 = dump(&parsed).unwrap();
        assert_eq!(bytes, bytes2);
    }

    #[test]
    fn test_userdef_table_roundtrip() {
        let mut doc = Doc::new();
        let table = doc.add(Node::UserDef {
            class: "Table".into(),
            data: encode_table_1d(&[0, 1, 0, 7]),
            ivars: Vec::new(),
        });
        doc.roots.push(table);
        let bytes = dump(&doc).unwrap();
        let parsed = parse(&bytes).unwrap();
        match parsed.node(parsed.roots[0]) {
            Node::UserDef { class, data, .. } => {
                assert_eq!(class, "Table");
                assert_eq!(decode_table(data), Some(vec![0, 1, 0, 7]));
            }
            other => panic!("nodo inesperado: {:?}", other),
        }
        assert_eq!(dump(&parsed).unwrap(), bytes);
    }

    #[test]
    fn test_multiple_streams() {
        let mut doc = Doc::new();
        let a = doc.add(Node::Fixnum(42));
        let b = doc.add(Node::Object {
            class: "Game_Party".into(),
            ivars: vec![],
        });
        doc.roots.push(a);
        doc.roots.push(b);
        let bytes = dump(&doc).unwrap();
        let parsed = parse(&bytes).unwrap();
        assert_eq!(parsed.roots.len(), 2);
        assert_eq!(parsed.as_i64(parsed.roots[0]), Some(42));
        assert!(matches!(parsed.node(parsed.roots[1]), Node::Object { class, .. } if class == "Game_Party"));
    }

    #[test]
    fn test_bad_header_rejected() {
        assert!(parse(&[1, 2, 3]).is_err());
        assert!(parse(&[]).is_err());
    }
}
