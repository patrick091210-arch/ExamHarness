use crate::db::Library;
use crate::error::AppResult;
use crate::keychain::{llm_account, mineru_account, SecretStore};
use crate::models::AppSettings;

pub fn load_settings(lib: &Library, secrets: &dyn SecretStore) -> AppResult<AppSettings> {
    Ok(AppSettings {
        adapter_mode: lib
            .get_setting("adapter_mode")?
            .unwrap_or_else(|| "mock".into()),
        mineru_mode: lib
            .get_setting("mineru_mode")?
            .unwrap_or_else(|| "cloud".into()),
        mineru_endpoint: lib
            .get_setting("mineru_endpoint")?
            .unwrap_or_else(|| "https://mineru.net".into()),
        llm_endpoint: lib
            .get_setting("llm_endpoint")?
            .unwrap_or_else(|| "https://api.openai.com".into()),
        llm_model: lib
            .get_setting("llm_model")?
            .unwrap_or_else(|| "gpt-4o-mini".into()),
        default_subject_id: lib
            .get_setting("default_subject_id")?
            .and_then(|v| v.parse().ok()),
        mineru_key_saved: secrets.has_secret(mineru_account()).unwrap_or(false),
        llm_key_saved: secrets.has_secret(llm_account()).unwrap_or(false),
    })
}

pub fn save_public_settings(lib: &Library, settings: &AppSettings) -> AppResult<()> {
    lib.put_setting("adapter_mode", &settings.adapter_mode)?;
    lib.put_setting("mineru_mode", &settings.mineru_mode)?;
    lib.put_setting("mineru_endpoint", &settings.mineru_endpoint)?;
    lib.put_setting("llm_endpoint", &settings.llm_endpoint)?;
    lib.put_setting("llm_model", &settings.llm_model)?;
    if let Some(id) = settings.default_subject_id {
        lib.put_setting("default_subject_id", &id.to_string())?;
    }
    Ok(())
}
