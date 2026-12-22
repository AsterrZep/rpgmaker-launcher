// ============================================================
//  RPG Maker Launcher - WebDAV Client
// ============================================================
// Cliente mínimo sobre HTTP (reqwest) para sincronizar partidas
// con servidores WebDAV: Nextcloud, OwnCloud, NAS, etc.
// Operaciones: MKCOL, PUT, GET, PROPFIND Depth 1.
// ============================================================

use std::time::Duration;

/// Construye la URL de un recurso dentro de la base WebDAV.
/// Codifica cada segmento (espacios, acentos...) y une con '/'.
pub fn join_url(base: &str, rel: &str) -> String {
    let base = base.trim().trim_end_matches('/');
    let mut out = String::from(base);
    for seg in rel.split('/').filter(|s| !s.is_empty()) {
        out.push('/');
        out.push_str(&encode_segment(seg));
    }
    out
}

/// Codifica un segmento de ruta según RFC 3986 (unreserved sin cambios).
pub fn encode_segment(segment: &str) -> String {
    let mut out = String::new();
    for b in segment.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// Decodifica escapes %XX de una ruta (para leer hrefs de PROPFIND).
pub fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
            if let Some(v) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// Extrae los nombres de archivo de una respuesta PROPFIND (Depth 1).
/// Ignora colecciones (href que termina en '/') y entradas repetidas.
pub fn parse_propfind_files(xml: &str) -> Vec<String> {
    let lower = xml.to_ascii_lowercase();
    let mut out: Vec<String> = Vec::new();
    let mut idx = 0usize;
    while let Some(pos) = lower[idx..].find("href>") {
        let start = idx + pos + 5;
        let Some(end_rel) = lower[start..].find("</") else {
            break;
        };
        let raw = xml[start..start + end_rel].trim();
        idx = start + end_rel + 2;
        let decoded = percent_decode(raw);
        let path = decoded.split(['?', '#']).next().unwrap_or("");
        if path.ends_with('/') {
            continue;
        }
        let Some(name) = path.rsplit('/').next() else {
            continue;
        };
        if name.is_empty() || name == "." || name == ".." {
            continue;
        }
        if !out.iter().any(|n| n == name) {
            out.push(name.to_string());
        }
    }
    out
}

/// Convierte el nombre de un juego en un segmento de ruta seguro.
pub fn safe_segment(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').to_string();
    if trimmed.is_empty() {
        "juego".to_string()
    } else {
        trimmed
    }
}

#[derive(Clone)]
pub struct WebDavClient {
    base_url: String,
    user: String,
    pass: String,
    client: reqwest::Client,
}

impl WebDavClient {
    pub fn new(base_url: &str, user: &str, pass: &str) -> Result<Self, String> {
        let base = base_url.trim().trim_end_matches('/').to_string();
        if base.is_empty() {
            return Err("URL de WebDAV no configurada".to_string());
        }
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(45))
            .build()
            .map_err(|e| format!("No se pudo crear cliente HTTP: {}", e))?;
        Ok(Self {
            base_url: base,
            user: user.trim().to_string(),
            pass: pass.to_string(),
            client,
        })
    }

    fn url(&self, rel: &str) -> String {
        join_url(&self.base_url, rel)
    }

    fn auth(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        if self.user.is_empty() {
            req
        } else {
            req.basic_auth(&self.user, Some(&self.pass))
        }
    }

    /// Crea la colección indicada (y sus padres). Ignora "ya existe" (405).
    async fn ensure_collection(&self, rel_dir: &str) -> Result<(), String> {
        let mut prefix = String::new();
        for seg in rel_dir.split('/').filter(|s| !s.is_empty()) {
            if !prefix.is_empty() {
                prefix.push('/');
            }
            prefix.push_str(seg);
            let url = self.url(&prefix);
            let req = self
                .client
                .request(reqwest::Method::from_bytes(b"MKCOL").unwrap(), &url);
            let resp = self
                .auth(req)
                .send()
                .await
                .map_err(|e| format!("WebDAV MKCOL {}: {}", url, e))?;
            let status = resp.status();
            if !(status.is_success() || status.as_u16() == 405 || status.as_u16() == 301) {
                return Err(format!("WebDAV MKCOL {} respondió {}", url, status));
            }
        }
        Ok(())
    }

    /// Sube un archivo a la ruta relativa, creando carpetas necesarias.
    pub async fn put_file(&self, rel: &str, data: Vec<u8>) -> Result<(), String> {
        if let Some((dir, _)) = rel.rsplit_once('/') {
            self.ensure_collection(dir).await?;
        }
        let url = self.url(rel);
        let req = self.client.put(&url);
        let resp = self
            .auth(req)
            .body(data)
            .send()
            .await
            .map_err(|e| format!("WebDAV PUT {}: {}", url, e))?;
        if resp.status().is_success() {
            Ok(())
        } else {
            Err(format!("WebDAV PUT {} respondió {}", url, resp.status()))
        }
    }

    /// Descarga un archivo. Devuelve None si no existe (404).
    pub async fn get_file(&self, rel: &str) -> Result<Option<Vec<u8>>, String> {
        let url = self.url(rel);
        let req = self.client.get(&url);
        let resp = self
            .auth(req)
            .send()
            .await
            .map_err(|e| format!("WebDAV GET {}: {}", url, e))?;
        let status = resp.status();
        if status.as_u16() == 404 {
            return Ok(None);
        }
        if !status.is_success() {
            return Err(format!("WebDAV GET {} respondió {}", url, status));
        }
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("WebDAV GET {}: {}", url, e))?;
        Ok(Some(bytes.to_vec()))
    }

    /// Lista los archivos de una colección. Una colección inexistente (404) da lista vacía.
    pub async fn list_files(&self, rel_dir: &str) -> Result<Vec<String>, String> {
        let url = self.url(rel_dir);
        let body = r#"<?xml version="1.0" encoding="utf-8"?>
<d:propfind xmlns:d="DAV:"><d:prop><d:resourcetype/></d:prop></d:propfind>"#;
        let req = self.client.request(
            reqwest::Method::from_bytes(b"PROPFIND").unwrap(),
            &url,
        );
        let resp = self
            .auth(req)
            .header("Depth", "1")
            .header("Content-Type", "application/xml; charset=utf-8")
            .body(body)
            .send()
            .await
            .map_err(|e| format!("WebDAV PROPFIND {}: {}", url, e))?;
        let status = resp.status();
        if status.as_u16() == 404 {
            return Ok(Vec::new());
        }
        if !(status.is_success() || status.as_u16() == 207) {
            return Err(format!("WebDAV PROPFIND {} respondió {}", url, status));
        }
        let xml = resp
            .text()
            .await
            .map_err(|e| format!("WebDAV PROPFIND {}: {}", url, e))?;
        Ok(parse_propfind_files(&xml))
    }

    /// Comprueba que la URL responde y que las credenciales son válidas.
    pub async fn test(&self) -> Result<(), String> {
        let url = self.url("");
        let body = r#"<?xml version="1.0" encoding="utf-8"?>
<d:propfind xmlns:d="DAV:"><d:prop><d:resourcetype/></d:prop></d:propfind>"#;
        let req = self.client.request(
            reqwest::Method::from_bytes(b"PROPFIND").unwrap(),
            &url,
        );
        let resp = self
            .auth(req)
            .header("Depth", "0")
            .header("Content-Type", "application/xml; charset=utf-8")
            .body(body)
            .send()
            .await
            .map_err(|e| format!("No se pudo conectar con {}: {}", url, e))?;
        let status = resp.status();
        if status.is_success() || status.as_u16() == 207 {
            Ok(())
        } else if status.as_u16() == 401 || status.as_u16() == 403 {
            Err(format!("WebDAV rechazó las credenciales ({})", status))
        } else {
            Err(format!("WebDAV respondió {} en {}", status, url))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_join_url_encodes_segments() {
        assert_eq!(join_url("https://nas.local/dav/", "Juego Uno/save/File 1.rvdata2"),
            "https://nas.local/dav/Juego%20Uno/save/File%201.rvdata2");
        assert_eq!(join_url("https://nas.local/dav", ""), "https://nas.local/dav");
    }

    #[test]
    fn test_parse_propfind_files() {
        let xml = r#"<?xml version="1.0"?>
<d:multistatus xmlns:d="DAV:">
  <d:response><d:href>/dav/Juego/save/</d:href></d:response>
  <d:response><d:href>/dav/Juego/save/File%201.rvdata2</d:href></d:response>
  <d:response><d:href>/dav/Juego/save/Save02.rxdata</d:href></d:response>
  <d:response><d:href>/dav/Juego/save/File%201.rvdata2</d:href></d:response>
</d:multistatus>"#;
        assert_eq!(
            parse_propfind_files(xml),
            vec!["File 1.rvdata2".to_string(), "Save02.rxdata".to_string()]
        );
    }

    #[test]
    fn test_safe_segment() {
        assert_eq!(safe_segment("My/Game: 2"), "My_Game_ 2");
        assert_eq!(safe_segment("   "), "juego");
    }

    #[tokio::test]
    async fn test_webdav_roundtrip_against_mock() {
        use axum::extract::State;
        use axum::http::{header, StatusCode};
        use axum::response::{IntoResponse, Response};
        use axum::routing::any;
        use axum::Router;
        use std::sync::{Arc, Mutex};

        type Store = Arc<Mutex<std::collections::HashMap<String, Vec<u8>>>>;

        async fn handler(State(store): State<Store>, req: axum::extract::Request) -> Response {
            let method = req.method().clone();
            let path = req.uri().path().to_string();
            match method.as_str() {
                "MKCOL" => StatusCode::CREATED.into_response(),
                "PUT" => {
                    let body = axum::body::to_bytes(req.into_body(), usize::MAX)
                        .await
                        .unwrap()
                        .to_vec();
                    store.lock().unwrap().insert(path, body);
                    StatusCode::CREATED.into_response()
                }
                "GET" => match store.lock().unwrap().get(&path) {
                    Some(b) => (StatusCode::OK, b.clone()).into_response(),
                    None => StatusCode::NOT_FOUND.into_response(),
                },
                "PROPFIND" => {
                    let keys: Vec<String> = store.lock().unwrap().keys().cloned().collect();
                    let mut xml = String::from("<d:multistatus xmlns:d=\"DAV:\">");
                    for k in keys {
                        xml.push_str(&format!(
                            "<d:response><d:href>{}</d:href></d:response>",
                            k
                        ));
                    }
                    xml.push_str("</d:multistatus>");
                    (
                        StatusCode::from_u16(207).unwrap(),
                        [(header::CONTENT_TYPE, "application/xml")],
                        xml,
                    )
                        .into_response()
                }
                _ => StatusCode::METHOD_NOT_ALLOWED.into_response(),
            }
        }

        let store: Store = Arc::new(Mutex::new(std::collections::HashMap::new()));
        let app = Router::new().route("/*rest", any(handler)).with_state(store);
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let base = format!("http://127.0.0.1:{}/dav", port);
        let client = WebDavClient::new(&base, "user", "pass").unwrap();
        client.test().await.unwrap();

        let rel = "Mi Juego/save/File 1.rvdata2";
        client.put_file(rel, b"datos".to_vec()).await.unwrap();
        let got = client.get_file(rel).await.unwrap();
        assert_eq!(got, Some(b"datos".to_vec()));
        assert_eq!(client.get_file("no/existe").await.unwrap(), None);

        let files = client.list_files("Mi Juego/save/").await.unwrap();
        assert_eq!(files, vec!["File 1.rvdata2".to_string()]);
    }
}
