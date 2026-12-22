use super::EmbeddingProvider;
use crate::error::{AppError, AppResult};
use crate::http::{blocking_client, read_json, require_endpoint};
use serde_json::{json, Value};
use std::time::Duration;

pub struct LiveEmbedder {
    pub endpoint: String,
    pub model: String,
    pub api_key: String,
    pub dimensions: usize,
    pub requires_key: bool,
}

impl LiveEmbedder {
    pub fn embed_with_timeout(&self, texts: &[String], timeout: Duration) -> AppResult<Vec<Vec<f32>>> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        if self.requires_key && self.api_key.trim().is_empty() {
            return Err(AppError::msg(
                "Add an embedding API key in Settings › Accounts, or switch to a local model.",
            ));
        }
        let endpoint = require_endpoint(&self.endpoint, "embedding")?;
        let client = blocking_client(timeout)?;
        let url = embeddings_url(&endpoint);
        let mut request = client.post(url).json(&json!({
            "model": self.model,
            "input": texts,
        }));
        if !self.api_key.trim().is_empty() {
            request = request.bearer_auth(self.api_key.trim());
        }
        let response: Value = read_json(request.send()?)?;
        parse_embeddings_response(&response, texts.len(), self.dimensions)
    }
}

impl EmbeddingProvider for LiveEmbedder {
    fn embed(&self, texts: &[String]) -> AppResult<Vec<Vec<f32>>> {
        self.embed_with_timeout(texts, Duration::from_secs(120))
    }

    fn dimensions(&self) -> usize {
        self.dimensions
    }

    fn model_name(&self) -> &str {
        &self.model
    }
}

pub fn embeddings_url(endpoint: &str) -> String {
    let trimmed = endpoint.trim().trim_end_matches('/');
    if trimmed.ends_with("/v1/embeddings") {
        trimmed.to_string()
    } else if trimmed.ends_with("/v1") {
        format!("{trimmed}/embeddings")
    } else {
        format!("{trimmed}/v1/embeddings")
    }
}

pub fn parse_embeddings_response(
    response: &Value,
    expected: usize,
    dimensions: usize,
) -> AppResult<Vec<Vec<f32>>> {
    let data = response
        .get("data")
        .and_then(|v| v.as_array())
        .ok_or_else(|| AppError::msg("The embedding service returned no vectors."))?;
    if data.len() != expected {
        return Err(AppError::msg(format!(
            "The embedding service returned {} vectors for {expected} texts.",
            data.len()
        )));
    }
    let mut ordered = vec![Vec::new(); expected];
    for (fallback, item) in data.iter().enumerate() {
        let index = item
            .get("index")
            .and_then(|v| v.as_u64())
            .unwrap_or(fallback as u64) as usize;
        if index >= expected {
            return Err(AppError::msg("The embedding service returned an unexpected index."));
        }
        let values = item
            .get("embedding")
            .and_then(|v| v.as_array())
            .ok_or_else(|| AppError::msg("The embedding service returned a malformed vector."))?;
        let mut vector: Vec<f32> = values
            .iter()
            .map(|v| v.as_f64().unwrap_or(0.0) as f32)
            .collect();
        if dimensions > 0 && vector.len() != dimensions {
            return Err(AppError::msg(format!(
                "The embedding model returned {} dimensions; this library expects {dimensions}. Change the model in Settings › Search, then re-embed.",
                vector.len()
            )));
        }
        l2_normalize(&mut vector);
        ordered[index] = vector;
    }
    if ordered.iter().any(|v| v.is_empty()) {
        return Err(AppError::msg("The embedding service skipped one or more texts."));
    }
    Ok(ordered)
}

pub fn l2_normalize(vector: &mut [f32]) {
    let norm = vector.iter().map(|v| v * v).sum::<f32>().sqrt();
    if norm > 0.0 {
        for value in vector.iter_mut() {
            *value /= norm;
        }
    }
}

pub fn default_endpoint_for(model: &str) -> &'static str {
    match model {
        "nomic-embed-text" | "bge-m3" => "http://127.0.0.1:11434",
        _ => "https://api.openai.com",
    }
}

pub fn dimensions_for(model: &str) -> usize {
    match model {
        "text-embedding-3-small" => 1536,
        "bge-m3" => 1024,
        "nomic-embed-text" => 768,
        "mock-embed" | "MiniLM local" => 384,
        _ => 384,
    }
}

pub fn provider_for(model: &str) -> &'static str {
    match model {
        "text-embedding-3-small" => "remote",
        _ => "local",
    }
}

pub fn requires_key(model: &str, endpoint: &str) -> bool {
    if model == "mock-embed" || model == "MiniLM local" {
        return false;
    }
    let lower = endpoint.to_lowercase();
    !(lower.contains("127.0.0.1") || lower.contains("localhost") || lower.contains("11434"))
}
