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
