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
        compile_engine: lib
            .get_setting("compile_engine")?
            .unwrap_or_else(|| "auto".into()),
        tectonic_timeout_sec: lib
            .get_setting("tectonic_timeout_sec")?
            .and_then(|v| v.parse().ok())
            .unwrap_or(120),
        default_template: lib
            .get_setting("default_template")?
            .unwrap_or_else(|| "mixed".into()),
        onboarding_complete: lib
            .get_setting("onboarding_complete")?
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false),
        auto_compile_preview: lib
            .get_setting("auto_compile_preview")?
            .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
            .unwrap_or(true),
        default_export_dir: lib
            .get_setting("default_export_dir")?
            .filter(|v| !v.trim().is_empty()),
        embedding_dimensions: lib
            .get_setting("embedding_dimensions")?
            .and_then(|v| v.parse::<usize>().ok()),
    })
}

pub fn save_public_settings(lib: &Library, settings: &AppSettings) -> AppResult<()> {
    let adapter_mode = match settings.adapter_mode.as_str() {
        "live" | "mock" => settings.adapter_mode.as_str(),
        _ => "mock",
    };
    lib.put_setting("adapter_mode", adapter_mode)?;
    lib.put_setting("mineru_mode", &settings.mineru_mode)?;
    if settings.mineru_endpoint.trim().is_empty() {
        return Err(crate::error::AppError::msg(
            "Set the MinerU endpoint in Settings › Accounts, or switch to Mock mode.",
        ));
    }
    if settings.llm_endpoint.trim().is_empty() {
        return Err(crate::error::AppError::msg(
            "Set the LLM endpoint in Settings › Accounts, or switch to Mock mode.",
        ));
    }
    if settings.embedding_endpoint.trim().is_empty() {
        return Err(crate::error::AppError::msg(
            "Set the embedding endpoint in Settings › Search, or switch to Mock mode.",
        ));
    }
    lib.put_setting("mineru_endpoint", settings.mineru_endpoint.trim())?;
    lib.put_setting("llm_endpoint", settings.llm_endpoint.trim())?;
    lib.put_setting("llm_model", settings.llm_model.trim())?;
    if let Some(id) = settings.default_subject_id {
        lib.put_setting("default_subject_id", &id.to_string())?;
    }
    lib.put_setting("search_mode", &settings.search_mode)?;
    let embed_model = settings.embedding_model.trim();
    let embed_model = if embed_model.is_empty() {
        "mock-embed"
    } else {
        embed_model
    };
    lib.put_setting("embedding_model", embed_model)?;
    lib.put_setting("embedding_endpoint", settings.embedding_endpoint.trim())?;
    let engine = match settings.compile_engine.as_str() {
        "tectonic" | "xelatex" | "pdflatex" | "auto" => settings.compile_engine.as_str(),
        _ => "auto",
    };
    lib.put_setting("compile_engine", engine)?;
    let timeout = settings.tectonic_timeout_sec.clamp(5, 600);
    lib.put_setting("tectonic_timeout_sec", &timeout.to_string())?;
    let template = match settings.default_template.as_str() {
        "ap_mcq" | "ap_frq" | "mixed" => settings.default_template.as_str(),
        _ => "mixed",
    };
    lib.put_setting("default_template", template)?;
    lib.put_setting(
        "onboarding_complete",
        if settings.onboarding_complete { "1" } else { "0" },
    )?;
    lib.put_setting(
        "auto_compile_preview",
        if settings.auto_compile_preview { "1" } else { "0" },
    )?;
    lib.put_setting(
        "default_export_dir",
        settings.default_export_dir.as_deref().unwrap_or("").trim(),
    )?;
    let dims = settings
        .embedding_dimensions
        .filter(|d| *d > 0 && !crate::adapters::embed::has_known_dimensions(embed_model))
        .or_else(|| lib.stored_dimensions_for_model(embed_model).ok().flatten())
        .unwrap_or_else(|| crate::adapters::embed::dimensions_for(embed_model));
    let model_id = lib.upsert_embedding_model(
        embed_model,
        dims as i64,
        crate::adapters::embed::provider_for(embed_model),
    )?;
    lib.put_setting("embedding_model_id", &model_id.to_string())?;
    lib.ensure_embedding_space(dims, embed_model)?;
    Ok(())
}
