use crate::error::{AppError, AppResult};
use reqwest::blocking::{Client, Response};
use serde_json::Value;
use std::time::Duration;

pub fn blocking_client(timeout: Duration) -> AppResult<Client> {
    let connect = timeout.min(Duration::from_secs(10));
    blocking_client_with(timeout, connect)
}

pub fn blocking_client_with(timeout: Duration, connect_timeout: Duration) -> AppResult<Client> {
    Client::builder()
        .timeout(timeout)
        .connect_timeout(connect_timeout)
        .build()
        .map_err(Into::into)
}

pub fn require_endpoint(endpoint: &str, label: &str) -> AppResult<String> {
    let trimmed = endpoint.trim();
    if trimmed.is_empty() {
        return Err(AppError::msg(format!(
            "Set the {label} endpoint in Settings, or switch to Mock mode."
        )));
    }
    Ok(trimmed.trim_end_matches('/').to_string())
}

/// Returns true when the endpoint points to the local machine or loopback,
/// where OpenAI-compatible servers such as LM Studio or Ollama do not require
/// an API key.
pub fn is_local_endpoint(endpoint: &str) -> bool {
    let lower = endpoint.trim().to_lowercase();
    lower.contains("127.0.0.1")
        || lower.contains("localhost")
        || lower.contains("[::1]")
        || lower.contains("0.0.0.0")
        || lower.contains(":11434")
        || lower.contains(":1234")
}

/// Normalizes an OpenAI-compatible base URL into a specific resource path
/// without doubling `/v1` or mangling versioned provider prefixes such as
/// DashScope (`/compatible-mode/v1`), Zhipu (`/api/paas/v4`), or Gemini
/// (`/v1beta/openai`).
pub fn openai_resource_url(endpoint: &str, resource: &str) -> String {
    let trimmed = endpoint.trim().trim_end_matches('/');
    let suffix = format!("/{resource}");
    if trimmed.ends_with(&suffix) {
        return trimmed.to_string();
    }
    // If the user pasted another full endpoint (e.g. .../chat/completions) while
    // we need .../models or .../embeddings, strip the trailing endpoint segment.
    let base = trimmed
        .strip_suffix("/chat/completions")
        .or_else(|| trimmed.strip_suffix("/embeddings"))
        .or_else(|| trimmed.strip_suffix("/models"))
        .unwrap_or(trimmed)
        .trim_end_matches('/');

    let has_version_prefix = base.ends_with("/v1")
        || base.ends_with("/v2")
        || base.ends_with("/v3")
        || base.ends_with("/v4")
        || base.ends_with("/openai")
        || base.ends_with("/v1beta");
    if has_version_prefix {
        format!("{base}/{resource}")
    } else {
        format!("{base}/v1/{resource}")
    }
}

pub fn chat_completions_url(endpoint: &str) -> String {
    openai_resource_url(endpoint, "chat/completions")
}

pub fn models_url(endpoint: &str) -> String {
    openai_resource_url(endpoint, "models")
}

pub fn ollama_tags_url(endpoint: &str) -> String {
    let trimmed = endpoint.trim().trim_end_matches('/');
    let base = trimmed
        .strip_suffix("/v1/chat/completions")
        .or_else(|| trimmed.strip_suffix("/v1/embeddings"))
        .or_else(|| trimmed.strip_suffix("/v1/models"))
        .or_else(|| trimmed.strip_suffix("/v1"))
        .unwrap_or(trimmed)
        .trim_end_matches('/');
    format!("{base}/api/tags")
}

pub fn read_json(response: Response) -> AppResult<Value> {
    let status = response.status();
    let url = response.url().to_string();
    let bytes = response.bytes().map_err(|err| {
        AppError::msg(format!(
            "Could not read the HTTP {} response from {url}: {err}",
            status.as_u16()
        ))
    })?;
    if !status.is_success() {
        return Err(AppError::msg(format!(
            "HTTP {} from {url}: {}",
            status.as_u16(),
            excerpt(&bytes)
        )));
    }
    serde_json::from_slice(&bytes).map_err(|_| {
        AppError::msg(format!(
            "HTTP {} from {url} was not JSON: {}",
            status.as_u16(),
            excerpt(&bytes)
        ))
    })
}

pub fn ensure_success(response: Response) -> AppResult<Response> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    let url = response.url().to_string();
    let bytes = response.bytes().unwrap_or_default();
    Err(AppError::msg(format!(
        "HTTP {} from {url}: {}",
        status.as_u16(),
        excerpt(&bytes)
    )))
}

pub fn excerpt(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return "(empty body)".into();
    }
    let mut chars = collapsed.chars();
    let short: String = chars.by_ref().take(180).collect();
    if chars.next().is_some() {
        format!("{short}…")
    } else {
        short
    }
}
