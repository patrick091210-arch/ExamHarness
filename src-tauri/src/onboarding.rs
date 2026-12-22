use crate::compile::engine_availability;
use crate::db::Library;
use crate::error::AppResult;
use crate::keychain::{embedding_account, llm_account, mineru_account, SecretStore};
use crate::models::OnboardingState;
use crate::settings::load_settings;

pub fn onboarding_state(lib: &Library, secrets: &dyn SecretStore) -> AppResult<OnboardingState> {
    let settings = load_settings(lib, secrets)?;
    let engines = engine_availability();
    let keys = settings.mineru_key_saved || settings.llm_key_saved || settings.embedding_key_saved;
    let (connectivity, detail) = if settings.adapter_mode == "mock" || !keys {
        (
            "mock".into(),
            "No API keys are required. Mock mode can import, search, compose, and compile.".into(),
        )
    } else {
        (
            "unchecked".into(),
            "Keys are saved. Check Connection to confirm the endpoints respond.".into(),
        )
    };
    Ok(OnboardingState {
        complete: settings.onboarding_complete,
        adapter_mode: settings.adapter_mode,
        mineru_key_saved: settings.mineru_key_saved,
        llm_key_saved: settings.llm_key_saved,
        embedding_key_saved: settings.embedding_key_saved,
        connectivity,
        connectivity_detail: detail,
        default_template: settings.default_template,
        tectonic_available: engines.tectonic,
        xelatex_available: engines.xelatex,
    })
}

pub fn init_default_library(lib: &Library) -> AppResult<()> {
    if lib.get_setting("adapter_mode")?.is_none() {
        lib.put_setting("adapter_mode", "mock")?;
    }
    if lib.get_setting("default_template")?.is_none() {
        lib.put_setting("default_template", "mixed")?;
    }
    if lib.get_setting("compile_engine")?.is_none() {
        lib.put_setting("compile_engine", "auto")?;
    }
    if lib.get_setting("tectonic_timeout_sec")?.is_none() {
        lib.put_setting("tectonic_timeout_sec", "120")?;
    }
    if lib.get_setting("search_mode")?.is_none() {
        lib.put_setting("search_mode", "hybrid")?;
    }
    if lib.get_setting("embedding_model")?.is_none() {
        lib.put_setting("embedding_model", "mock-embed")?;
    }
    std::fs::create_dir_all(lib.root.join("templates"))?;
    let marker = lib.root.join("templates").join("default-mixed.txt");
    if !marker.exists() {
        std::fs::write(
            marker,
            "APForge default exam template: mixed MCQ and FRQ, College Board style.\n",
        )?;
    }
    Ok(())
}

pub fn complete_onboarding(
    lib: &Library,
    secrets: &dyn SecretStore,
    use_mock: bool,
    template: &str,
) -> AppResult<OnboardingState> {
    init_default_library(lib)?;
    let keys = secrets.has_secret(mineru_account()).unwrap_or(false)
        || secrets.has_secret(llm_account()).unwrap_or(false)
        || secrets.has_secret(embedding_account()).unwrap_or(false);
    if use_mock || !keys {
        lib.put_setting("adapter_mode", "mock")?;
        lib.put_setting("embedding_model", "mock-embed")?;
    }
    let template = match template {
        "ap_mcq" | "ap_frq" | "mixed" => template,
        _ => "mixed",
    };
    lib.put_setting("default_template", template)?;
    lib.put_setting("onboarding_complete", "1")?;
    onboarding_state(lib, secrets)
}

pub fn check_connectivity(lib: &Library, secrets: &dyn SecretStore) -> AppResult<OnboardingState> {
    let mut state = onboarding_state(lib, secrets)?;
    let settings = load_settings(lib, secrets)?;
    if settings.adapter_mode == "mock"
        || !(settings.mineru_key_saved || settings.llm_key_saved || settings.embedding_key_saved)
    {
        lib.put_setting("adapter_mode", "mock")?;
        state.adapter_mode = "mock".into();
        state.connectivity = "mock".into();
        state.connectivity_detail =
            "Keys are absent, so APForge stays in mock mode. Import and compile still work.".into();
        return Ok(state);
    }

    let endpoint = match crate::http::require_endpoint(&settings.llm_endpoint, "LLM") {
        Ok(endpoint) => endpoint,
        Err(err) => {
            state.connectivity = "failed".into();
            state.connectivity_detail = err.to_string();
            return Ok(state);
        }
    };
    let url = format!("{endpoint}/v1/models");
    match crate::http::blocking_client_with(
        std::time::Duration::from_secs(5),
        std::time::Duration::from_secs(3),
    )
    .and_then(|client| {
        let mut req = client.get(&url);
        if let Ok(Some(key)) = secrets.get_secret(llm_account()) {
            req = req.bearer_auth(key);
        }
        req.send().map_err(Into::into)
    }) {
        Ok(response) if response.status().is_success() => {
            state.connectivity = "ok".into();
            state.connectivity_detail = "The LLM endpoint responded.".into();
        }
        Ok(response) if matches!(response.status().as_u16(), 401 | 403) => {
            state.connectivity = "failed".into();
            state.connectivity_detail =
                "The LLM endpoint responded, but the saved key was rejected. Update it in Settings › Accounts.".into();
        }
        Ok(response) => {
            let status = response.status();
            let excerpt = response
                .bytes()
                .map(|bytes| crate::http::excerpt(&bytes))
                .unwrap_or_else(|_| "(unreadable body)".into());
            state.connectivity = "failed".into();
            state.connectivity_detail = format!(
                "The LLM endpoint returned HTTP {}: {excerpt}. Check the endpoint in Settings, or continue in mock mode.",
                status.as_u16()
            );
        }
        Err(err) => {
            state.connectivity = "failed".into();
            state.connectivity_detail = format!(
                "Could not reach the LLM endpoint. {err} Continue in mock mode, or check the network and keys."
            );
        }
    }
    Ok(state)
}
