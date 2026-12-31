use serde_json::json;
use thiserror::Error;

const DEFAULT_MODEL_CANDIDATES: &[&str] = &[
    "gemini-3.8-flash",
    "gemini-3.5-flash",
    "gemini-2.5-flash",
    "gemini-2.0-flash",
];

const DRAFT_SYSTEM_PROMPT: &str = "Eres un coach competitivo de League of Legends. Responde SIEMPRE en español conciso (máximo 3 viñetas cortas). Usa ÚNICAMENTE los datos numéricos y nombres presentes en el JSON recibido. Nunca inventes porcentajes de victoria, counters, objetos ni eventos fuera del JSON. Si la confianza es 'low', adviértelo en 1 frase.";

const POSTGAME_SYSTEM_PROMPT: &str = "Eres un coach macro de League of Legends. Responde SIEMPRE en español estructurado y directo: 1) Resumen corto por fase (Early/Mid/Late), 2) Principal error prioritario con timestamp exacto si aparece en el JSON, 3) Un único objetivo medible para la siguiente partida. Usa SOLO los datos del JSON; nunca inventes números ni jugadas.";

#[derive(Debug, Error)]
pub enum GeminiError {
    #[error("No hay Gemini API Key configurada.")]
    MissingKey,
    #[error("Invalid Gemini model identifier")]
    InvalidModel,
    #[error("Gemini API error (HTTP {status}): {detail}")]
    HttpStatus { status: u16, detail: String },
    #[error("Network error calling Gemini API: {0}")]
    Network(String),
    #[error("Unexpected Gemini response format")]
    InvalidResponse,
}

fn scrub(text: &str, secret: &str) -> String {
    if secret.is_empty() {
        text.to_string()
    } else {
        text.replace(secret, "[REDACTED]")
    }
}

pub fn is_valid_gemini_model(model: &str) -> bool {
    !model.is_empty()
        && model.len() <= 64
        && model
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-' | '_'))
}

/// Picks the best available text/flash `generateContent` model from a `/v1beta/models` response.
pub fn select_best_flash_model(models_body: &serde_json::Value) -> Option<String> {
    let models = models_body.get("models")?.as_array()?;
    let mut flash_candidates: Vec<String> = Vec::new();
    let mut fallback_candidates: Vec<String> = Vec::new();

    for m in models {
        let supports_generate = m
            .get("supportedGenerationMethods")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .any(|x| x.as_str() == Some("generateContent"))
            })
            .unwrap_or(false);
        if !supports_generate {
            continue;
        }
        let raw_name = m.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let short = raw_name.strip_prefix("models/").unwrap_or(raw_name).trim();
        if !is_valid_gemini_model(short) {
            continue;
        }
        if short.contains("embedding")
            || short.contains("tts")
            || short.contains("image")
            || short.contains("audio")
            || short.contains("veo")
            || short.contains("imagen")
            || short.contains("aqa")
        {
            continue;
        }
        if short.starts_with("gemini-") && short.contains("flash") && !short.contains("preview") && !short.contains("exp") {
            flash_candidates.push(short.to_string());
        } else if short.starts_with("gemini-") && !short.contains("exp") {
            fallback_candidates.push(short.to_string());
        }
    }

    // Prefer our known stable candidates in order if listed.
    for preferred in DEFAULT_MODEL_CANDIDATES {
        if flash_candidates.iter().any(|c| c == preferred) {
            return Some((*preferred).to_string());
        }
    }
    // Otherwise pick the highest lexicographical stable flash model (e.g. gemini-3.8-flash > gemini-3.5-flash).
    flash_candidates.sort();
    flash_candidates
        .pop()
        .or_else(|| {
            fallback_candidates.sort();
            fallback_candidates.pop()
        })
}

async fn discover_live_model(http: &reqwest::Client, key: &str) -> Option<String> {
    let resp = http
        .get("https://generativelanguage.googleapis.com/v1beta/models")
        .header("x-goog-api-key", key)
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body: serde_json::Value = resp.json().await.ok()?;
    select_best_flash_model(&body)
}

async fn call_generate(
    http: &reqwest::Client,
    key: &str,
    model: &str,
    payload: &serde_json::Value,
) -> Result<String, GeminiError> {
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
    );
    let resp = http
        .post(&url)
        .header("x-goog-api-key", key)
        .json(payload)
        .send()
        .await
        .map_err(|e| GeminiError::Network(scrub(&e.to_string(), key)))?;

    let status = resp.status().as_u16();
    if !resp.status().is_success() {
        let raw_err = resp.text().await.unwrap_or_default();
        let scrubbed = scrub(&raw_err, key);
        let detail = serde_json::from_str::<serde_json::Value>(&scrubbed)
            .ok()
            .and_then(|v| v.get("error")?.get("message")?.as_str().map(str::to_string))
            .unwrap_or_else(|| scrubbed.chars().take(160).collect());
        return Err(GeminiError::HttpStatus { status, detail });
    }

    let body: serde_json::Value = resp
        .json()
        .await
        .map_err(|_| GeminiError::InvalidResponse)?;
    let text = body
        .get("candidates")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .and_then(|c| c.get("content"))
        .and_then(|c| c.get("parts"))
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .and_then(|p| p.get("text"))
        .and_then(|v| v.as_str())
        .ok_or(GeminiError::InvalidResponse)?;

    Ok(text.trim().to_string())
}

pub async fn generate_coaching_text(
    http: &reqwest::Client,
    api_key: &str,
    model: &str,
    mode: &str,
    compact_json: &serde_json::Value,
) -> Result<(String, String), GeminiError> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err(GeminiError::MissingKey);
    }
    let system_prompt = if mode == "postgame" {
        POSTGAME_SYSTEM_PROMPT
    } else {
        DRAFT_SYSTEM_PROMPT
    };
    let clean_model = if model.trim().is_empty() {
        DEFAULT_MODEL_CANDIDATES[0]
    } else {
        model.trim()
    };
    if !is_valid_gemini_model(clean_model) {
        return Err(GeminiError::InvalidModel);
    }
    let payload = json!({
        "systemInstruction": {
            "parts": [{ "text": system_prompt }]
        },
        "contents": [{
            "role": "user",
            "parts": [{ "text": compact_json.to_string() }]
        }],
        "generationConfig": {
            "temperature": 0.3,
            "maxOutputTokens": 450
        }
    });

    match call_generate(http, key, clean_model, &payload).await {
        Ok(text) => Ok((text, clean_model.to_string())),
        Err(GeminiError::HttpStatus { status: 404, .. }) => {
            // Configured model was retired or unavailable for this key: discover a live flash model automatically.
            if let Some(live_model) = discover_live_model(http, key).await {
                if live_model != clean_model {
                    let text = call_generate(http, key, &live_model, &payload).await?;
                    return Ok((text, live_model));
                }
            }
            for fallback in DEFAULT_MODEL_CANDIDATES {
                if *fallback == clean_model {
                    continue;
                }
                if let Ok(text) = call_generate(http, key, fallback, &payload).await {
                    return Ok((text, (*fallback).to_string()));
                }
            }
            Err(GeminiError::HttpStatus {
                status: 404,
                detail: format!(
                    "El modelo '{clean_model}' no está disponible para tu API key. Actualiza el modelo en Ajustes."
                ),
            })
        }
        Err(other) => Err(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_stable_flash_model_and_skips_non_text_models() {
        let body = json!({
            "models": [
                {
                    "name": "models/text-embedding-004",
                    "supportedGenerationMethods": ["embedContent"]
                },
                {
                    "name": "models/gemini-3.5-flash-tts",
                    "supportedGenerationMethods": ["generateContent"]
                },
                {
                    "name": "models/gemini-3.5-flash",
                    "supportedGenerationMethods": ["generateContent"]
                },
                {
                    "name": "models/gemini-3.8-flash-preview",
                    "supportedGenerationMethods": ["generateContent"]
                }
            ]
        });
        assert_eq!(
            select_best_flash_model(&body).as_deref(),
            Some("gemini-3.5-flash")
        );
    }

    #[test]
    fn rejects_path_injection_model_ids() {
        assert!(!is_valid_gemini_model("../models/evil"));
        assert!(!is_valid_gemini_model("gemini-3.5-flash?x=1"));
        assert!(is_valid_gemini_model("gemini-3.5-flash"));
    }
}
