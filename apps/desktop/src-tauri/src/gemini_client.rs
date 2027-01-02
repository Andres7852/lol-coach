use serde_json::json;
use thiserror::Error;

const DEFAULT_MODEL_CANDIDATES: &[&str] = &[
    "gemini-3.5-flash",
    "gemini-3.5-flash-lite",
    "gemini-2.5-flash",
    "gemini-2.5-flash-lite",
    "gemini-3.8-flash",
    "gemini-2.0-flash",
];

const DRAFT_SYSTEM_PROMPT: &str = "Eres un coach competitivo de League of Legends. Responde SIEMPRE en español con Markdown limpio y escaneable usando exactamente esta estructura:
### Veredicto de Draft
1 frase directa con la recomendación principal.
### Top Picks Recomendados
- **Campeón**: razón breve usando solo datos del JSON (score, counter, sinergia o confianza).
### Alertas de Composición
- Máximo 2 puntos cortos (daño AD/AP, frontline o riesgo de muestra baja si la confianza es 'low').
> Consejo clave de ejecución en 1 línea.
Usa ÚNICAMENTE los datos numéricos y nombres presentes en el JSON recibido. Nunca inventes porcentajes de victoria, counters, objetos ni eventos fuera del JSON.";

const POSTGAME_SYSTEM_PROMPT: &str = "Eres un coach macro de League of Legends. Responde SIEMPRE en español con Markdown limpio y estructurado usando exactamente estas secciones:
### Resumen por Fases
- **Early / Mid / Late**: evaluación directa con los números del JSON.
### Error Prioritario
- Describe el mayor leak con su **timestamp exacto** si aparece en el JSON.
### Objetivo para la Próxima Partida
> 1 meta concreta y medible en 1 línea.
Usa SOLO los datos del JSON; nunca inventes números ni jugadas.";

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

pub fn should_fallback_error(err: &GeminiError) -> bool {
    match err {
        GeminiError::HttpStatus { status, .. } => {
            matches!(*status, 404 | 429 | 500 | 502 | 503 | 504)
        }
        GeminiError::Network(_) => true,
        GeminiError::MissingKey | GeminiError::InvalidModel | GeminiError::InvalidResponse => false,
    }
}

/// Lists stable text/flash `generateContent` models from `/v1beta/models`, ordered by preference.
pub fn rank_live_flash_models(models_body: &serde_json::Value) -> Vec<String> {
    let Some(models) = models_body.get("models").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut flash_candidates: Vec<String> = Vec::new();
    let mut lite_candidates: Vec<String> = Vec::new();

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
            || short.contains("exp")
            || short.contains("preview")
        {
            continue;
        }
        if short.starts_with("gemini-") && short.contains("flash-lite") {
            lite_candidates.push(short.to_string());
        } else if short.starts_with("gemini-") && short.contains("flash") {
            flash_candidates.push(short.to_string());
        }
    }

    let mut ordered: Vec<String> = Vec::new();
    for preferred in DEFAULT_MODEL_CANDIDATES {
        if (flash_candidates.iter().any(|c| c == preferred)
            || lite_candidates.iter().any(|c| c == preferred))
            && !ordered.iter().any(|x| x == preferred)
        {
            ordered.push((*preferred).to_string());
        }
    }
    flash_candidates.sort();
    flash_candidates.reverse();
    lite_candidates.sort();
    lite_candidates.reverse();
    for c in flash_candidates.into_iter().chain(lite_candidates) {
        if !ordered.contains(&c) {
            ordered.push(c);
        }
    }
    ordered
}

pub fn select_best_flash_model(models_body: &serde_json::Value) -> Option<String> {
    rank_live_flash_models(models_body).into_iter().next()
}

async fn discover_live_models(http: &reqwest::Client, key: &str) -> Vec<String> {
    let Ok(resp) = http
        .get("https://generativelanguage.googleapis.com/v1beta/models")
        .header("x-goog-api-key", key)
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await
    else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(body) = resp.json::<serde_json::Value>().await else {
        return Vec::new();
    };
    rank_live_flash_models(&body)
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
        .timeout(std::time::Duration::from_secs(18))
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

    // Try configured model first; if unavailable, overloaded (503/429), or timed out,
    // automatically cascade through live Flash & Flash-Lite models.
    let first_err = match call_generate(http, key, clean_model, &payload).await {
        Ok(text) => return Ok((text, clean_model.to_string())),
        Err(e) if should_fallback_error(&e) => e,
        Err(other) => return Err(other),
    };

    let mut candidates = discover_live_models(http, key).await;
    for fallback in DEFAULT_MODEL_CANDIDATES {
        if !candidates.iter().any(|c| c == fallback) {
            candidates.push((*fallback).to_string());
        }
    }

    let mut last_err = first_err;
    for cand in candidates.into_iter().filter(|c| c != clean_model).take(4) {
        match call_generate(http, key, &cand, &payload).await {
            Ok(text) => return Ok((text, cand)),
            Err(e) if should_fallback_error(&e) => {
                last_err = e;
            }
            Err(other) => return Err(other),
        }
    }

    Err(last_err)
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
    fn fallback_triggers_on_404_503_429_and_network_errors() {
        assert!(should_fallback_error(&GeminiError::HttpStatus { status: 404, detail: String::new() }));
        assert!(should_fallback_error(&GeminiError::HttpStatus { status: 503, detail: String::new() }));
        assert!(should_fallback_error(&GeminiError::HttpStatus { status: 429, detail: String::new() }));
        assert!(should_fallback_error(&GeminiError::Network("timeout".into())));
        assert!(!should_fallback_error(&GeminiError::HttpStatus { status: 401, detail: String::new() }));
        assert!(!should_fallback_error(&GeminiError::InvalidModel));
    }

    #[test]
    fn rejects_path_injection_model_ids() {
        assert!(!is_valid_gemini_model("../models/evil"));
        assert!(!is_valid_gemini_model("gemini-3.5-flash?x=1"));
        assert!(is_valid_gemini_model("gemini-3.5-flash"));
    }
}
