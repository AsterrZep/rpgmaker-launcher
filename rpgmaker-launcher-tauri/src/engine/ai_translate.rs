// ============================================================
//  RPG Maker Launcher - AI Translation (OpenAI-compatible API)
// ============================================================
// Traduce lotes de textos usando cualquier servidor compatible
// con /v1/chat/completions: OpenAI, Ollama, LM Studio, Groq...
// ============================================================

use serde_json::Value;
use std::collections::HashMap;
use std::time::Duration;

pub const DEFAULT_BASE_URL: &str = "https://api.openai.com/v1";
pub const DEFAULT_MODEL: &str = "gpt-4o-mini";
/// Textos por petición (lotes pequeños = respuestas JSON más fiables)
pub const BATCH_SIZE: usize = 20;

fn lang_name(code: &str) -> String {
    match code.trim().to_ascii_lowercase().as_str() {
        "es" => "Spanish (español)".to_string(),
        "en" => "English".to_string(),
        "pt" | "pt-br" => "Brazilian Portuguese (português)".to_string(),
        "fr" => "French (français)".to_string(),
        "de" => "German (Deutsch)".to_string(),
        "it" => "Italian (italiano)".to_string(),
        "ja" => "Japanese (日本語)".to_string(),
        "ko" => "Korean (한국어)".to_string(),
        "zh" | "zh-cn" => "Simplified Chinese (简体中文)".to_string(),
        "ru" => "Russian (русский)".to_string(),
        other => other.to_string(),
    }
}

/// URL final de chat/completions a partir de la URL base configurada
pub fn chat_url(base_url: &str) -> String {
    let b = base_url.trim().trim_end_matches('/');
    let b = if b.is_empty() { DEFAULT_BASE_URL } else { b };
    if b.ends_with("/chat/completions") {
        b.to_string()
    } else {
        format!("{}/chat/completions", b)
    }
}

fn system_prompt(target_lang: &str, glossary: &[(String, String)]) -> String {
    let mut prompt = format!(
        "You are a professional video game localizer. Translate the RPG Maker game strings in the user's JSON object into {}. \
Preserve every RPG Maker control code and placeholder exactly as written, for example \\N[1], \\C[2], \\V[3], \\n, %1, %2, {{0}}, <br>. \
Preserve leading/trailing spaces and line breaks. Do not add explanations or notes. \
Return ONLY a valid JSON object with the same keys as the input and the translated strings as values.",
        lang_name(target_lang)
    );
    if !glossary.is_empty() {
        prompt.push_str("\nUse this glossary consistently for these terms (source => target):");
        for (term, translation) in glossary.iter().take(200) {
            let term: String = term.trim().chars().take(80).collect();
            let translation: String = translation.trim().chars().take(80).collect();
            if !term.is_empty() && !translation.is_empty() {
                prompt.push_str(&format!("\n- {} => {}", term, translation));
            }
        }
    }
    prompt
}

/// Parser tolerante de la respuesta del modelo.
/// Acepta un objeto {indice: traduccion}, una lista de strings o
/// una lista de objetos {id/index/i, translation/text} y quita ```.
pub fn parse_ai_response(content: &str) -> HashMap<usize, String> {
    let mut out = HashMap::new();
    let mut text = content.trim();

    // Quitar bloques de código markdown
    if text.starts_with("```") {
        if let Some(nl) = text.find('\n') {
            text = &text[nl + 1..];
        } else {
            text = text.trim_start_matches('`').trim();
        }
        if let Some(end) = text.rfind("```") {
            text = &text[..end];
        }
        text = text.trim();
    }

    // Recortar hasta el primer objeto/lista JSON
    let start = text.find(|c| c == '{' || c == '[');
    let end = text.rfind(|c| c == '}' || c == ']');
    let Some((s, e)) = start.zip(end) else {
        return out;
    };
    if e <= s {
        return out;
    }
    let slice = &text[s..=e];
    let Ok(value) = serde_json::from_str::<Value>(slice) else {
        return out;
    };

    let mut obj = &value;
    if let Some(inner) = value.get("translations").or_else(|| value.get("items")) {
        obj = inner;
    }

    match obj {
        Value::Object(map) => {
            for (k, v) in map {
                if let (Ok(idx), Some(s)) = (k.parse::<usize>(), v.as_str()) {
                    out.insert(idx, s.to_string());
                }
            }
        }
        Value::Array(arr) => {
            for (pos, item) in arr.iter().enumerate() {
                match item {
                    Value::String(s) => {
                        out.insert(pos, s.clone());
                    }
                    Value::Object(o) => {
                        let idx = o
                            .get("id")
                            .or_else(|| o.get("index"))
                            .or_else(|| o.get("i"))
                            .and_then(|v| {
                                v.as_u64()
                                    .map(|n| n as usize)
                                    .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
                            })
                            .unwrap_or(pos);
                        if let Some(t) = o
                            .get("translation")
                            .or_else(|| o.get("text"))
                            .or_else(|| o.get("traduccion"))
                            .and_then(|v| v.as_str())
                        {
                            out.insert(idx, t.to_string());
                        }
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }

    out
}

/// Traduce un lote de textos. Devuelve un mapa índice local -> traducción.
pub async fn translate_batch(
    client: &reqwest::Client,
    base_url: &str,
    api_key: &str,
    model: &str,
    texts: &[String],
    target_lang: &str,
    glossary: &[(String, String)],
) -> Result<HashMap<usize, String>, String> {
    if texts.is_empty() {
        return Ok(HashMap::new());
    }

    let mut input = serde_json::Map::new();
    for (i, t) in texts.iter().enumerate() {
        input.insert(i.to_string(), Value::String(t.clone()));
    }
    let user_content = serde_json::to_string(&input).map_err(|e| e.to_string())?;
    let model = if model.trim().is_empty() { DEFAULT_MODEL } else { model.trim() };

    let body = serde_json::json!({
        "model": model,
        "temperature": 0.2,
        "messages": [
            { "role": "system", "content": system_prompt(target_lang, glossary) },
            { "role": "user", "content": user_content }
        ]
    });

    let url = chat_url(base_url);
    let mut req = client.post(&url).json(&body);
    if !api_key.trim().is_empty() {
        req = req.bearer_auth(api_key.trim());
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("No se pudo conectar con la IA ({}): {}", url, e))?;

    let status = resp.status();
    let raw = resp.text().await.map_err(|e| format!("Error leyendo respuesta: {}", e))?;
    if !status.is_success() {
        let snippet: String = raw.chars().take(300).collect();
        return Err(format!("La IA respondió {}: {}", status.as_u16(), snippet.trim()));
    }

    let json: Value = serde_json::from_str(&raw).map_err(|e| format!("Respuesta no JSON: {}", e))?;
    let content = json
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(|c| c.as_str())
        .ok_or_else(|| "La respuesta de la IA no trae choices[0].message.content".to_string())?;

    let parsed = parse_ai_response(content);
    if parsed.is_empty() {
        return Err("La IA no devolvió traducciones válidas en JSON".to_string());
    }
    Ok(parsed)
}

/// Cliente HTTP con timeout amplio para lotes de traducción
pub fn build_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|e| format!("No se pudo crear cliente HTTP: {}", e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_chat_url() {
        assert_eq!(chat_url(""), "https://api.openai.com/v1/chat/completions");
        assert_eq!(
            chat_url("http://localhost:11434/v1/"),
            "http://localhost:11434/v1/chat/completions"
        );
        assert_eq!(
            chat_url("https://api.example.com/v1/chat/completions"),
            "https://api.example.com/v1/chat/completions"
        );
    }

    #[test]
    fn test_parse_object_with_fences() {
        let content = "```json\n{\"0\":\"Hola\",\"1\":\"Adiós\"}\n```";
        let map = parse_ai_response(content);
        assert_eq!(map.get(&0).map(|s| s.as_str()), Some("Hola"));
        assert_eq!(map.get(&1).map(|s| s.as_str()), Some("Adiós"));
    }

    #[test]
    fn test_parse_array_and_wrapped() {
        let list = "[\"Uno\",\"Dos\"]";
        let map = parse_ai_response(list);
        assert_eq!(map.get(&1).map(|s| s.as_str()), Some("Dos"));

        let wrapped = "{\"translations\":{\"2\":\"Tres\"}}";
        let map = parse_ai_response(wrapped);
        assert_eq!(map.get(&2).map(|s| s.as_str()), Some("Tres"));

        let objs = "{\"items\":[{\"id\":0,\"text\":\"Cero\"},{\"index\":\"1\",\"translation\":\"Uno\"}]}";
        let map = parse_ai_response(objs);
        assert_eq!(map.get(&0).map(|s| s.as_str()), Some("Cero"));
        assert_eq!(map.get(&1).map(|s| s.as_str()), Some("Uno"));
    }

    #[test]
    fn test_system_prompt_includes_glossary() {
        let g = vec![("Guild".to_string(), "Gremio".to_string())];
        let p = system_prompt("es", &g);
        assert!(p.contains("Spanish"));
        assert!(p.contains("Guild => Gremio"));
    }

    #[test]
    fn test_parse_invalid() {
        assert!(parse_ai_response("lo siento, no puedo").is_empty());
        assert!(parse_ai_response("{roto").is_empty());
    }

    #[tokio::test]
    async fn test_translate_batch_against_mock_api() {
        use axum::{extract::State, http::HeaderMap, routing::post, Json, Router};
        use std::sync::{Arc, Mutex};

        #[derive(Clone)]
        struct Seen {
            auth: Arc<Mutex<String>>,
            model: Arc<Mutex<String>>,
            user: Arc<Mutex<String>>,
        }

        async fn handler(
            State(seen): State<Seen>,
            headers: HeaderMap,
            Json(body): Json<Value>,
        ) -> Json<Value> {
            *seen.auth.lock().unwrap() = headers
                .get("authorization")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_string();
            *seen.model.lock().unwrap() = body["model"].as_str().unwrap_or("").to_string();
            let user = body["messages"][1]["content"].as_str().unwrap_or("").to_string();
            *seen.user.lock().unwrap() = user.clone();

            let input: serde_json::Map<String, Value> = serde_json::from_str(&user).unwrap();
            let mut out = serde_json::Map::new();
            for (k, v) in input {
                if let Some(s) = v.as_str() {
                    out.insert(k, Value::String(format!("ES:{}", s)));
                }
            }
            let content = serde_json::to_string(&out).unwrap();
            Json(serde_json::json!({
                "choices": [{"message": {"content": content}}]
            }))
        }

        let seen = Seen {
            auth: Arc::new(Mutex::new(String::new())),
            model: Arc::new(Mutex::new(String::new())),
            user: Arc::new(Mutex::new(String::new())),
        };
        let app = Router::new()
            .route("/v1/chat/completions", post(handler))
            .with_state(seen.clone());
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = build_client().unwrap();
        let texts = vec!["Hello".to_string(), "World".to_string()];
        let base = format!("http://127.0.0.1:{}/v1", port);
        let glossary = vec![("Hello".to_string(), "Hola".to_string())];
        let res = translate_batch(
            &client,
            &base,
            "secret-key",
            "my-model",
            &texts,
            "es",
            &glossary,
        )
        .await
        .unwrap();

        assert_eq!(res.get(&0).map(|s| s.as_str()), Some("ES:Hello"));
        assert_eq!(res.get(&1).map(|s| s.as_str()), Some("ES:World"));
        assert_eq!(*seen.auth.lock().unwrap(), "Bearer secret-key");
        assert_eq!(*seen.model.lock().unwrap(), "my-model");
        assert!(seen.user.lock().unwrap().contains("Hello"));
    }
}
