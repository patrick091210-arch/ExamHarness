use crate::adapters::embed::{embeddings_url, parse_embeddings_response};
use crate::compile::engine_availability;
use crate::db::Library;
use crate::error::{AppError, AppResult};
use crate::http::{
    blocking_client_with, is_local_endpoint, models_url, ollama_tags_url, require_endpoint,
};
use crate::keychain::{embedding_account, llm_account, mineru_account, SecretStore};
use crate::models::AppSettings;
use crate::settings::load_settings;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize)]
pub struct ServiceLight {
    pub service: String,
    pub light: String,
    pub friendly_message: String,
    pub suggested_action: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteModelInfo {
    pub id: String,
    pub is_embedding: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceTestRequest {
    pub service: String,
    pub endpoint: String,
    pub model: Option<String>,
    pub mineru_mode: Option<String>,
    pub api_key: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceTestResult {
    pub service: String,
    pub light: String,
    pub friendly_message: String,
    pub detail: Option<String>,
    pub latency_ms: u64,
    pub detected_models: Vec<RemoteModelInfo>,
    pub detected_dimensions: Option<usize>,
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
    let llm_url = models_url(&settings.llm_endpoint);
    let embed_url = models_url(&settings.embedding_endpoint);
    let embed_is_mock = settings.embedding_model == "mock-embed";
    let mineru_key = config.mineru_key.as_deref();
    let llm_key = config.llm_key.as_deref();
    let same_host = !settings.llm_endpoint.trim().is_empty()
        && settings
            .embedding_endpoint
            .trim()
            .trim_end_matches('/')
            .eq_ignore_ascii_case(settings.llm_endpoint.trim().trim_end_matches('/'));
    let embed_key = config
        .embedding_key
        .as_deref()
        .filter(|k| !k.trim().is_empty())
        .or(if same_host { llm_key } else { None });

    std::thread::scope(|s| {
        let h_mineru = s.spawn(|| probe("mineru", &mineru_url, mineru_key, "文档识别服务"));
        let h_llm = s.spawn(|| probe("llm", &llm_url, llm_key, "AI 模型"));
        let h_embed = s.spawn(|| {
            if embed_is_mock {
                light("embedding", "green", "智能搜题使用内置离线索引。", "none")
            } else {
                probe("embedding", &embed_url, embed_key, "智能搜题")
            }
        });
        let h_typeset = s.spawn(typeset_light);
        vec![
            h_mineru.join().unwrap_or_else(|_| light("mineru", "red", "无法检测文档识别服务。", "recheck")),
            h_llm.join().unwrap_or_else(|_| light("llm", "red", "无法检测 AI 模型。", "recheck")),
            h_embed.join().unwrap_or_else(|_| light("embedding", "red", "无法检测智能搜题。", "recheck")),
            h_typeset.join().unwrap_or_else(|_| light("typeset", "red", "无法检测排版引擎。", "recheck")),
        ]
    })
}

/// Fetches available models from an OpenAI-compatible `/v1/models` endpoint,
/// falling back to Ollama's native `/api/tags` endpoint when needed.
pub fn fetch_remote_models(endpoint: &str, api_key: Option<&str>) -> AppResult<Vec<RemoteModelInfo>> {
    let base = require_endpoint(endpoint, "API")?;
    let client = blocking_client_with(Duration::from_secs(8), Duration::from_secs(4))?;
    let url = models_url(&base);
    let mut req = client.get(&url);
    if let Some(key) = api_key.map(str::trim).filter(|k| !k.is_empty()) {
        req = req.bearer_auth(key);
    }
    let primary = req.send();
    if let Ok(resp) = primary {
        if resp.status().is_success() {
            if let Ok(val) = resp.json::<Value>() {
                let models = parse_openai_models(&val);
                if !models.is_empty() {
                    return Ok(models);
                }
            }
        } else if matches!(resp.status().as_u16(), 401 | 403) {
            return Err(AppError::msg(format!(
                "HTTP {}：密钥不正确或没有权限访问模型列表。",
                resp.status().as_u16()
            )));
        }
    }

    // Fallback: Ollama `/api/tags`
    let tags_url = ollama_tags_url(&base);
    let mut ollama_req = client.get(&tags_url);
    if let Some(key) = api_key.map(str::trim).filter(|k| !k.is_empty()) {
        ollama_req = ollama_req.bearer_auth(key);
    }
    match ollama_req.send() {
        Ok(resp) if resp.status().is_success() => {
            let val: Value = resp
                .json()
                .map_err(|e| AppError::msg(format!("模型列表解析失败：{e}")))?;
            Ok(parse_ollama_models(&val))
        }
        Ok(resp) => Err(AppError::msg(format!(
            "服务返回 HTTP {}，请确认服务地址支持 OpenAI 兼容接口或手动输入模型名称。",
            resp.status().as_u16()
        ))),
        Err(err) => Err(AppError::msg(friendly_connect_error(&base, "llm", &err.to_string()))),
    }
}

fn parse_openai_models(val: &Value) -> Vec<RemoteModelInfo> {
    let mut ids: Vec<String> = val
        .get("data")
        .and_then(|d| d.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| item.get("id").and_then(|s| s.as_str()).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    ids.sort();
    ids.dedup();
    ids.into_iter()
        .map(|id| RemoteModelInfo {
            is_embedding: looks_like_embedding_model(&id),
            id,
        })
        .collect()
}

fn parse_ollama_models(val: &Value) -> Vec<RemoteModelInfo> {
    let mut ids: Vec<String> = val
        .get("models")
        .and_then(|d| d.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| item.get("name").and_then(|s| s.as_str()).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    ids.sort();
    ids.dedup();
    ids.into_iter()
        .map(|id| RemoteModelInfo {
            is_embedding: looks_like_embedding_model(&id),
            id,
        })
        .collect()
}

fn looks_like_embedding_model(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.contains("embed")
        || lower.contains("bge-")
        || lower.contains("e5-")
        || lower.contains("gte-")
        || lower.contains("minilm")
        || lower.contains("rerank")
}

/// Tests a single service using arbitrary unsaved form values (endpoint, model,
/// optional key) and returns latency, detected models, or vector dimensions.
pub fn test_single_service(
    req: &ServiceTestRequest,
    resolved_key: Option<&str>,
) -> ServiceTestResult {
    let started = Instant::now();
    let elapsed = || started.elapsed().as_millis() as u64;
    match req.service.as_str() {
        "typeset" => {
            let light = typeset_light();
            ServiceTestResult {
                service: "typeset".into(),
                light: light.light,
                friendly_message: light.friendly_message,
                detail: engine_availability().tectonic_path,
                latency_ms: elapsed(),
                detected_models: Vec::new(),
                detected_dimensions: None,
                suggested_action: light.suggested_action,
            }
        }
        "mineru" => test_mineru_service(req, resolved_key, started),
        "llm" => test_llm_service(req, resolved_key, started),
        "embedding" => test_embedding_service(req, resolved_key, started),
        other => ServiceTestResult {
            service: other.into(),
            light: "red".into(),
            friendly_message: format!("未知服务类型：{other}"),
            detail: None,
            latency_ms: elapsed(),
            detected_models: Vec::new(),
            detected_dimensions: None,
            suggested_action: "none".into(),
        },
    }
}

fn test_mineru_service(
    req: &ServiceTestRequest,
    key: Option<&str>,
    started: Instant,
) -> ServiceTestResult {
    let elapsed = || started.elapsed().as_millis() as u64;
    let endpoint = req.endpoint.trim();
    if endpoint.is_empty() {
        return ServiceTestResult {
            service: "mineru".into(),
            light: "red".into(),
            friendly_message: "请先填写文档识别服务地址。".into(),
            detail: None,
            latency_ms: elapsed(),
            detected_models: Vec::new(),
            detected_dimensions: None,
            suggested_action: "open_settings".into(),
        };
    }
    let mode = req.mineru_mode.as_deref().unwrap_or("cloud");
    let has_key = key.map(|k| !k.trim().is_empty()).unwrap_or(false);
    if mode == "cloud" && !has_key {
        return ServiceTestResult {
            service: "mineru".into(),
            light: "yellow".into(),
            friendly_message: "MinerU 云端模式需要填写 API 密钥。".into(),
            detail: Some(endpoint.into()),
            latency_ms: elapsed(),
            detected_models: Vec::new(),
            detected_dimensions: None,
            suggested_action: "update_key".into(),
        };
    }
    let l = probe("mineru", endpoint, key, "文档识别服务");
    ServiceTestResult {
        service: "mineru".into(),
        light: l.light,
        friendly_message: l.friendly_message,
        detail: Some(endpoint.into()),
        latency_ms: elapsed(),
        detected_models: Vec::new(),
        detected_dimensions: None,
        suggested_action: l.suggested_action,
    }
}

fn test_llm_service(
    req: &ServiceTestRequest,
    key: Option<&str>,
    started: Instant,
) -> ServiceTestResult {
    let elapsed = || started.elapsed().as_millis() as u64;
    let endpoint = req.endpoint.trim();
    if endpoint.is_empty() {
        return ServiceTestResult {
            service: "llm".into(),
            light: "red".into(),
            friendly_message: "请先填写 AI 服务地址（Base URL）。".into(),
            detail: None,
            latency_ms: elapsed(),
            detected_models: Vec::new(),
            detected_dimensions: None,
            suggested_action: "open_settings".into(),
        };
    }
    let has_key = key.map(|k| !k.trim().is_empty()).unwrap_or(false);
    if !is_local_endpoint(endpoint) && !has_key {
        return ServiceTestResult {
            service: "llm".into(),
            light: "yellow".into(),
            friendly_message: "云端 AI 服务需要填写 API 密钥。".into(),
            detail: Some(models_url(endpoint)),
            latency_ms: elapsed(),
            detected_models: Vec::new(),
            detected_dimensions: None,
            suggested_action: "update_key".into(),
        };
    }
    match fetch_remote_models(endpoint, key) {
        Ok(models) => {
            let requested = req.model.as_deref().map(str::trim).unwrap_or("");
            let matched = !requested.is_empty() && models.iter().any(|m| m.id == requested);
            let msg = if models.is_empty() {
                "AI 服务已连通（服务端未返回模型列表，可手动输入模型名称）。".to_string()
            } else if matched {
                format!("AI 服务已连接，已确认模型“{requested}”可用（共 {} 个模型）。", models.len())
            } else if !requested.is_empty() {
                format!(
                    "AI 服务已连通（共 {} 个模型），但列表中未找到“{requested}”，建议从下拉列表选择。",
                    models.len()
                )
            } else {
                format!("AI 服务已连接，共发现 {} 个可用模型。", models.len())
            };
            ServiceTestResult {
                service: "llm".into(),
                light: if !requested.is_empty() && !models.is_empty() && !matched {
                    "yellow".into()
                } else {
                    "green".into()
                },
                friendly_message: msg,
                detail: Some(models_url(endpoint)),
                latency_ms: elapsed(),
                detected_models: models,
                detected_dimensions: None,
                suggested_action: "none".into(),
            }
        }
        Err(err) => {
            let text = err.to_string();
            let light_color = if text.contains("401") || text.contains("403") {
                "yellow"
            } else {
                "red"
            };
            ServiceTestResult {
                service: "llm".into(),
                light: light_color.into(),
                friendly_message: text.clone(),
                detail: Some(models_url(endpoint)),
                latency_ms: elapsed(),
                detected_models: Vec::new(),
                detected_dimensions: None,
                suggested_action: if light_color == "yellow" {
                    "update_key".into()
                } else {
                    "recheck".into()
                },
            }
        }
    }
}

fn test_embedding_service(
    req: &ServiceTestRequest,
    key: Option<&str>,
    started: Instant,
) -> ServiceTestResult {
    let elapsed = || started.elapsed().as_millis() as u64;
    let model = req.model.as_deref().map(str::trim).unwrap_or("");
    if model == "mock-embed" {
        return ServiceTestResult {
            service: "embedding".into(),
            light: "green".into(),
            friendly_message: "已选择内置离线索引（384 维），无需联网即可使用。".into(),
            detail: None,
            latency_ms: elapsed(),
            detected_models: Vec::new(),
            detected_dimensions: Some(384),
            suggested_action: "none".into(),
        };
    }
    let endpoint = req.endpoint.trim();
    if endpoint.is_empty() {
        return ServiceTestResult {
            service: "embedding".into(),
            light: "red".into(),
            friendly_message: "请先填写智能搜题服务地址，或切换为“内置离线索引”。".into(),
            detail: None,
            latency_ms: elapsed(),
            detected_models: Vec::new(),
            detected_dimensions: None,
            suggested_action: "open_settings".into(),
        };
    }
    let has_key = key.map(|k| !k.trim().is_empty()).unwrap_or(false);
    if !is_local_endpoint(endpoint) && !has_key {
        return ServiceTestResult {
            service: "embedding".into(),
            light: "yellow".into(),
            friendly_message: "云端向量服务需要填写 API 密钥。".into(),
            detail: Some(embeddings_url(endpoint)),
            latency_ms: elapsed(),
            detected_models: Vec::new(),
            detected_dimensions: None,
            suggested_action: "update_key".into(),
        };
    }
    if model.is_empty() {
        // Fall back to discovering models when no model name is entered yet.
        let models = fetch_remote_models(endpoint, key).unwrap_or_default();
        return ServiceTestResult {
            service: "embedding".into(),
            light: if models.is_empty() { "yellow".into() } else { "green".into() },
            friendly_message: if models.is_empty() {
                "服务已填写，请输入或选择一个向量模型名称后再测试。".into()
            } else {
                format!("已连通服务，共发现 {} 个模型，请选择一个向量模型。", models.len())
            },
            detail: Some(embeddings_url(endpoint)),
            latency_ms: elapsed(),
            detected_models: models,
            detected_dimensions: None,
            suggested_action: "none".into(),
        };
    }
    let url = embeddings_url(endpoint);
    let client = match blocking_client_with(Duration::from_secs(10), Duration::from_secs(4)) {
        Ok(c) => c,
        Err(e) => {
            return ServiceTestResult {
                service: "embedding".into(),
                light: "red".into(),
                friendly_message: format!("无法初始化网络客户端：{e}"),
                detail: Some(url),
                latency_ms: elapsed(),
                detected_models: Vec::new(),
                detected_dimensions: None,
                suggested_action: "recheck".into(),
            };
        }
    };
    let mut http_req = client.post(&url).json(&json!({
        "model": model,
        "input": ["APForge embedding probe"]
    }));
    if let Some(k) = key.map(str::trim).filter(|k| !k.is_empty()) {
        http_req = http_req.bearer_auth(k);
    }
    match http_req.send() {
        Ok(resp) if resp.status().is_success() => match resp.json::<Value>() {
            Ok(val) => match parse_embeddings_response(&val, 1, 0) {
                Ok(vecs) => {
                    let dims = vecs.first().map(|v| v.len());
                    let models = fetch_remote_models(endpoint, key).unwrap_or_default();
                    ServiceTestResult {
                        service: "embedding".into(),
                        light: "green".into(),
                        friendly_message: format!(
                            "智能搜题已连接：模型“{model}”实测返回 {} 维向量。",
                            dims.unwrap_or(0)
                        ),
                        detail: Some(url),
                        latency_ms: elapsed(),
                        detected_models: models,
                        detected_dimensions: dims,
                        suggested_action: "none".into(),
                    }
                }
                Err(e) => ServiceTestResult {
                    service: "embedding".into(),
                    light: "yellow".into(),
                    friendly_message: format!("接口已响应，但向量数据格式异常：{e}"),
                    detail: Some(url),
                    latency_ms: elapsed(),
                    detected_models: Vec::new(),
                    detected_dimensions: None,
                    suggested_action: "open_settings".into(),
                },
            },
            Err(e) => ServiceTestResult {
                service: "embedding".into(),
                light: "yellow".into(),
                friendly_message: format!("接口返回的不是有效 JSON：{e}"),
                detail: Some(url),
                latency_ms: elapsed(),
                detected_models: Vec::new(),
                detected_dimensions: None,
                suggested_action: "open_settings".into(),
            },
        },
        Ok(resp) if matches!(resp.status().as_u16(), 401 | 403) => ServiceTestResult {
            service: "embedding".into(),
            light: "yellow".into(),
            friendly_message: "智能搜题已连通，但 API 密钥不正确或无权限。".into(),
            detail: Some(url),
            latency_ms: elapsed(),
            detected_models: Vec::new(),
            detected_dimensions: None,
            suggested_action: "update_key".into(),
        },
        Ok(resp) => {
            let status = resp.status().as_u16();
            let body = resp.bytes().unwrap_or_default();
            let snippet = crate::http::excerpt(&body);
            ServiceTestResult {
                service: "embedding".into(),
                light: "yellow".into(),
                friendly_message: format!(
                    "向量接口返回 HTTP {status}，请确认模型“{model}”已加载且支持 /embeddings。"
                ),
                detail: Some(format!("{url} -> {snippet}")),
                latency_ms: elapsed(),
                detected_models: Vec::new(),
                detected_dimensions: None,
                suggested_action: "open_settings".into(),
            }
        }
        Err(err) => ServiceTestResult {
            service: "embedding".into(),
            light: "red".into(),
            friendly_message: friendly_connect_error(endpoint, "embedding", &err.to_string()),
            detail: Some(url),
            latency_ms: elapsed(),
            detected_models: Vec::new(),
            detected_dimensions: None,
            suggested_action: "recheck".into(),
        },
    }
}

fn friendly_connect_error(url: &str, service: &str, raw_err: &str) -> String {
    let text = raw_err.to_lowercase();
    let local = is_local_endpoint(url);
    if text.contains("127.0.0.1:1234") || url.contains(":1234") || (service == "llm" && local && !url.contains(":11434")) {
        "LM Studio 没有运行。打开 LM Studio 并启动本地服务器后再试。".to_string()
    } else if text.contains("127.0.0.1:11434") || url.contains(":11434") {
        "Ollama 没有运行。打开 Ollama 应用后再试。".to_string()
    } else if service == "mineru" && local {
        "文档识别服务没有运行。请确认本地识别服务已启动、地址正确。".to_string()
    } else if service == "embedding" && local {
        "本机智能搜题服务没有运行。请确认 LM Studio 或 Ollama 已启动。".to_string()
    } else {
        format!("连不上服务（{url}）。请检查网络或服务地址。")
    }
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
            let message = friendly_connect_error(url, service, &err.to_string());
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
