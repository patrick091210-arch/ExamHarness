use crate::compile::engine_availability;
use crate::db::Library;
use crate::error::AppResult;
use crate::http::blocking_client;
use crate::keychain::{embedding_account, llm_account, mineru_account, SecretStore};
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

pub fn check_services(lib: &Library, secrets: &dyn SecretStore) -> AppResult<Vec<ServiceLight>> {
    let settings = load_settings(lib, secrets)?;
    let keys_saved = settings.mineru_key_saved && settings.llm_key_saved;
    if settings.adapter_mode == "mock" && !keys_saved {
        return Ok(vec![
            light("mineru", "green", "示例模式：文档识别使用内置样题。", "none"),
            light("llm", "green", "示例模式：不需要 AI 模型。", "none"),
            light("embedding", "green", "示例模式：智能搜题使用内置索引。", "none"),
            typeset_light(),
        ]);
    }
    Ok(vec![
        probe(
            "mineru",
            &settings.mineru_endpoint,
            secrets.get_secret(mineru_account())?.as_deref(),
            "文档识别服务",
        ),
        probe(
            "llm",
            &format!("{}/v1/models", settings.llm_endpoint.trim_end_matches('/')),
            secrets.get_secret(llm_account())?.as_deref(),
            "AI 模型",
        ),
        probe(
            "embedding",
            &format!("{}/v1/models", settings.embedding_endpoint.trim_end_matches('/')),
            secrets.get_secret(embedding_account())?.as_deref(),
            "智能搜题",
        ),
        typeset_light(),
    ])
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
    let client = match blocking_client(Duration::from_secs(8)) {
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
