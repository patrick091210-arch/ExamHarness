use crate::db::Library;
use crate::error::AppResult;
use crate::keychain::{embedding_account, llm_account, mineru_account, SecretStore};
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
        search_mode: lib
            .get_setting("search_mode")?
            .unwrap_or_else(|| "hybrid".into()),
        embedding_model: lib
            .get_setting("embedding_model")?
            .unwrap_or_else(|| "mock-embed".into()),
        embedding_endpoint: lib
            .get_setting("embedding_endpoint")?
            .unwrap_or_else(|| "https://api.openai.com".into()),
        embedding_key_saved: secrets.has_secret(embedding_account()).unwrap_or(false),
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
    lib.put_setting("search_mode", &settings.search_mode)?;
    lib.put_setting("embedding_model", &settings.embedding_model)?;
    lib.put_setting("embedding_endpoint", &settings.embedding_endpoint)?;
    let model_id = lib.upsert_embedding_model(
        &settings.embedding_model,
        crate::adapters::embed::dimensions_for(&settings.embedding_model) as i64,
        crate::adapters::embed::provider_for(&settings.embedding_model),
    )?;
    lib.put_setting("embedding_model_id", &model_id.to_string())?;
    lib.ensure_embedding_space(
        crate::adapters::embed::dimensions_for(&settings.embedding_model),
        &settings.embedding_model,
    )?;
    Ok(())
}
