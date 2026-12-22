use super::EmbeddingProvider;
use crate::error::{AppError, AppResult};
use crate::http::{blocking_client, is_local_endpoint, openai_resource_url, read_json, require_endpoint};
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
    openai_resource_url(endpoint, "embeddings")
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
        if vector.is_empty() {
            return Err(AppError::msg("The embedding service returned an empty vector."));
        }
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
    if let Some(first_len) = ordered.first().map(|v| v.len()) {
        if ordered.iter().any(|v| v.len() != first_len) {
            return Err(AppError::msg("The embedding service returned inconsistent vector dimensions."));
        }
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
    let lower = model.to_lowercase();
    if lower.contains("qwen3-embedding") {
        return "http://127.0.0.1:1234";
    }
    match model {
        "nomic-embed-text" | "bge-m3" | "mxbai-embed-large" => "http://127.0.0.1:11434",
        _ => "https://api.openai.com",
    }
}

pub fn dimensions_for(model: &str) -> usize {
    let lower = model.to_lowercase();
    if lower.contains("text-embedding-3-large") {
        return 3072;
    }
    if lower.contains("text-embedding-3-small") || lower.contains("text-embedding-ada-002") {
        return 1536;
    }
    if lower.contains("qwen3-embedding-8b") {
        return 4096;
    }
    if lower.contains("qwen3-embedding-4b") {
        return 2560;
    }
    if lower.contains("qwen3-embedding-0.6b")
        || lower.contains("bge-m3")
        || lower.contains("bge-large")
        || lower.contains("mxbai-embed-large")
    {
        return 1024;
    }
    if lower.contains("nomic-embed") || lower.contains("bge-base") {
        return 768;
    }
    match model {
        "mock-embed" | "MiniLM local" => 384,
        _ => 384,
    }
}

/// Returns true when the model's vector dimension is known statically; custom
/// or user-typed models return false so the runtime auto-detects their actual
/// output dimension on the first embedding response.
pub fn has_known_dimensions(model: &str) -> bool {
    let lower = model.to_lowercase();
    matches!(model, "mock-embed" | "MiniLM local")
        || lower.contains("text-embedding-3-small")
        || lower.contains("text-embedding-3-large")
        || lower.contains("text-embedding-ada-002")
        || lower.contains("bge-m3")
        || lower.contains("bge-large")
        || lower.contains("bge-base")
        || lower.contains("nomic-embed")
        || lower.contains("mxbai-embed-large")
        || lower.contains("qwen3-embedding-0.6b")
        || lower.contains("qwen3-embedding-4b")
        || lower.contains("qwen3-embedding-8b")
}

pub fn provider_for(model: &str) -> &'static str {
    let lower = model.to_lowercase();
    if lower.contains("openai") || lower.contains("text-embedding-3") || lower.contains("ada-002") {
        "remote"
    } else {
        "local"
    }
}

pub fn requires_key(model: &str, endpoint: &str) -> bool {
    if model == "mock-embed" || model == "MiniLM local" {
        return false;
    }
    !is_local_endpoint(endpoint)
}
