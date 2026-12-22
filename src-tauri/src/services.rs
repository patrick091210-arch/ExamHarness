use crate::compile::engine_availability;
use crate::db::Library;
use crate::error::AppResult;
use crate::http::blocking_client_with;
use crate::keychain::{embedding_account, llm_account, mineru_account, SecretStore};
use crate::models::AppSettings;
use crate::settings::load_settings;
use serde::Serialize;
use std::time::Duration;

#[derive(Debug, Clone, Serialize)]
pub struct ServiceLight {
    pub service: String,
    pub light: String,
    pub friendly_message: String,
    pub suggested_action: String,
}

/// Snapshot of settings + secrets needed to probe services without holding any
/// SQLite mutex during network I/O.
pub struct ServiceProbeConfig {
    pub settings: AppSettings,
    pub mineru_key: Option<String>,
    pub llm_key: Option<String>,
    pub embedding_key: Option<String>,
}

pub fn load_probe_config(lib: &Library, secrets: &dyn SecretStore) -> AppResult<ServiceProbeConfig> {
    let settings = load_settings(lib, secrets)?;
    let mineru_key = secrets.get_secret(mineru_account())?;
    let llm_key = secrets.get_secret(llm_account())?;
    let embedding_key = secrets.get_secret(embedding_account())?;
    Ok(ServiceProbeConfig {
        settings,
        mineru_key,
        llm_key,
        embedding_key,
    })
}

pub fn check_services(lib: &Library, secrets: &dyn SecretStore) -> AppResult<Vec<ServiceLight>> {
    let config = load_probe_config(lib, secrets)?;
    Ok(check_services_with_config(&config))
}

/// Probes all four services concurrently so an unreachable endpoint never
/// multiplies latency across the UI.
pub fn check_services_with_config(config: &ServiceProbeConfig) -> Vec<ServiceLight> {
    let settings = &config.settings;
    let keys_saved = settings.mineru_key_saved && settings.llm_key_saved;
    if settings.adapter_mode == "mock" && !keys_saved {
        return vec![
            light("mineru", "green", "示例模式：文档识别使用内置样题。", "none"),
            light("llm", "green", "示例模式：不需要 AI 模型。", "none"),
            light("embedding", "green", "示例模式：智能搜题使用内置索引。", "none"),
            typeset_light(),
        ];
    }
    let mineru_url = settings.mineru_endpoint.clone();
    let llm_url = format!("{}/v1/models", settings.llm_endpoint.trim_end_matches('/'));
    let embed_url = format!(
        "{}/v1/models",
        settings.embedding_endpoint.trim_end_matches('/')
    );
    let mineru_key = config.mineru_key.as_deref();
    let llm_key = config.llm_key.as_deref();
    let embed_key = config.embedding_key.as_deref();

    std::thread::scope(|s| {
        let h_mineru = s.spawn(|| probe("mineru", &mineru_url, mineru_key, "文档识别服务"));
        let h_llm = s.spawn(|| probe("llm", &llm_url, llm_key, "AI 模型"));
        let h_embed = s.spawn(|| probe("embedding", &embed_url, embed_key, "智能搜题"));
        let h_typeset = s.spawn(typeset_light);
        vec![
            h_mineru.join().unwrap_or_else(|_| light("mineru", "red", "无法检测文档识别服务。", "recheck")),
            h_llm.join().unwrap_or_else(|_| light("llm", "red", "无法检测AI 模型。", "recheck")),
            h_embed.join().unwrap_or_else(|_| light("embedding", "red", "无法检测智能搜题。", "recheck")),
            h_typeset.join().unwrap_or_else(|_| light("typeset", "red", "无法检测排版引擎。", "recheck")),
        ]
    })
}

fn typeset_light() -> ServiceLight {
    let engines = engine_availability();
    if engines.tectonic || engines.xelatex || engines.pdflatex {
        light("typeset", "green", "高精度试卷排版已就绪。", "none")
    } else {
        light(
            "typeset",
            "red",
            "高精度排版组件缺失，请重新安装 APForge。",
            "recheck",
        )
    }
}

fn probe(service: &str, url: &str, key: Option<&str>, label: &str) -> ServiceLight {
    let client = match blocking_client_with(Duration::from_secs(5), Duration::from_secs(3)) {
        Ok(client) => client,
        Err(_) => {
            return light(service, "red", &format!("无法检测{label}。"), "recheck");
        }
    };
    let mut req = client.get(url);
    if let Some(key) = key {
        if !key.is_empty() {
            req = req.bearer_auth(key);
        }
    }
    match req.send() {
        Ok(response) if response.status().is_success() => {
            light(service, "green", &format!("{label}已连接。"), "none")
        }
        Ok(response) if matches!(response.status().as_u16(), 401 | 403) => light(
            service,
            "yellow",
            &format!("{label}已连通，但密钥不正确。"),
            "update_key",
        ),
        Ok(response) => light(
            service,
            "yellow",
            &format!("{label}返回了 HTTP {}。", response.status().as_u16()),
            "open_settings",
        ),
        Err(err) => {
            let text = err.to_string().to_lowercase();
            let local = url.contains("127.0.0.1") || url.contains("localhost");
            let message = if text.contains("127.0.0.1:1234")
                || url.contains(":1234")
                || (service == "llm" && local)
            {
                "LM Studio 没有运行。打开 LM Studio 并加载模型后再试。".to_string()
            } else if text.contains("127.0.0.1:11434") || url.contains(":11434") {
                "Ollama 没有运行。打开 Ollama 应用后再试。".to_string()
            } else if service == "mineru" && local {
                "文档识别服务没有运行。请确认识别服务已启动、地址正确。".to_string()
            } else {
                format!("连不上{label}。请确认服务已启动。")
            };
            light(service, "red", &message, "recheck")
        }
    }
}

fn light(service: &str, light: &str, message: &str, action: &str) -> ServiceLight {
    ServiceLight {
        service: service.into(),
        light: light.into(),
        friendly_message: message.into(),
        suggested_action: action.into(),
    }
}
