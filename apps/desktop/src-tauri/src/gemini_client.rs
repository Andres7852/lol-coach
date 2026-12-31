use serde_json::json;
use thiserror::Error;

const DRAFT_SYSTEM_PROMPT: &str = "Eres un coach competitivo de League of Legends. Responde SIEMPRE en español conciso (máximo 3 viñetas cortas). Usa ÚNICAMENTE los datos numéricos y nombres presentes en el JSON recibido. Nunca inventes porcentajes de victoria, counters, objetos ni eventos fuera del JSON. Si la confianza es 'low', adviértelo en 1 frase.";

const POSTGAME_SYSTEM_PROMPT: &str = "Eres un coach macro de League of Legends. Responde SIEMPRE en español estructurado y directo: 1) Resumen corto por fase (Early/Mid/Late), 2) Principal error prioritario con timestamp exacto si aparece en el JSON, 3) Un único objetivo medible para la siguiente partida. Usa SOLO los datos del JSON; nunca inventes números ni jugadas.";

#[derive(Debug, Error)]
pub enum GeminiError {
    #[error("No hay Gemini API Key configurada.")]
    MissingKey,
    #[error("Gemini API error (HTTP {0})")]
    HttpStatus(u16),
    #[error("Network error calling Gemini API: {0}")]
    Network(String),
    #[error("Invalid Gemini model identifier")]
    InvalidModel,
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

fn is_valid_gemini_model(model: &str) -> bool {
    !model.is_empty()
        && model.len() <= 64
        && model
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-' | '_'))
}

pub async fn generate_coaching_text(
    http: &reqwest::Client,
    api_key: &str,
    model: &str,
    mode: &str,
    compact_json: &serde_json::Value,
) -> Result<String, GeminiError> {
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
        "gemini-2.5-flash"
    } else {
        model.trim()
    };
    if !is_valid_gemini_model(clean_model) {
        return Err(GeminiError::InvalidModel);
    }
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{clean_model}:generateContent"
    );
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

    let resp = http
        .post(&url)
        .header("x-goog-api-key", key)
        .json(&payload)
        .send()
        .await
        .map_err(|e| GeminiError::Network(scrub(&e.to_string(), key)))?;

    let status = resp.status().as_u16();
    if !resp.status().is_success() {
        return Err(GeminiError::HttpStatus(status));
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
