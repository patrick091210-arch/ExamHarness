use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("{0}")]
    Message(String),
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Zip(#[from] zip::result::ZipError),
    #[error("{}", format_http_error(.0))]
    Http(#[from] reqwest::Error),
    #[error("The task was cancelled.")]
    Cancelled,
    #[error(transparent)]
    Image(#[from] image::ImageError),
}

impl AppError {
    pub fn msg(text: impl Into<String>) -> Self {
        Self::Message(text.into())
    }
}

fn format_http_error(err: &reqwest::Error) -> String {
    if err.is_timeout() {
        return format!("The request timed out. {err}");
    }
    if err.is_decode() {
        if let Some(status) = err.status() {
            return format!(
                "HTTP {} returned a body that could not be decoded.",
                status.as_u16()
            );
        }
        return "The HTTP response body could not be decoded.".into();
    }
    if let Some(status) = err.status() {
        return format!("HTTP {}: {err}", status.as_u16());
    }
    err.to_string()
}

impl From<AppError> for String {
    fn from(value: AppError) -> Self {
        value.to_string()
    }
}

pub type AppResult<T> = Result<T, AppError>;
