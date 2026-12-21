use super::MinerUParser;
use crate::error::{AppError, AppResult};
use crate::http::{blocking_client, ensure_success, read_json, require_endpoint};
use crate::models::ParsedDocument;
use reqwest::blocking::{multipart, Client};
use serde_json::{json, Value};
use std::fs::{self, File};
use std::io::{copy, Cursor};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};
use zip::ZipArchive;

pub struct CloudMinerU {
    pub endpoint: String,
    pub token: String,
}

pub struct CustomMinerU {
    pub endpoint: String,
    pub token: Option<String>,
}

impl MinerUParser for CloudMinerU {
    fn parse_file(&self, source: &Path, work_dir: &Path) -> AppResult<ParsedDocument> {
        parse_cloud_v4(&self.endpoint, &self.token, source, work_dir)
    }
    fn parse_file_with(
        &self,
        source: &Path,
        work_dir: &Path,
        on_tick: &mut dyn FnMut(super::ParseTick),
        cancel: &dyn Fn() -> bool,
    ) -> AppResult<ParsedDocument> {
        parse_cloud_v4_with(&self.endpoint, &self.token, source, work_dir, on_tick, cancel)
    }
}

impl MinerUParser for CustomMinerU {
    fn parse_file(&self, source: &Path, work_dir: &Path) -> AppResult<ParsedDocument> {
        let endpoint = self.endpoint.trim_end_matches('/');
        if endpoint.contains("mineru.net") || endpoint.contains("/api/v4") {
            let token = self.token.clone().unwrap_or_default();
            return parse_cloud_v4(endpoint, &token, source, work_dir);
        }
        parse_custom_local(endpoint, self.token.as_deref(), source, work_dir)
    }
    fn parse_file_with(
        &self,
        source: &Path,
        work_dir: &Path,
        on_tick: &mut dyn FnMut(super::ParseTick),
        cancel: &dyn Fn() -> bool,
    ) -> AppResult<ParsedDocument> {
        let endpoint = self.endpoint.trim_end_matches('/');
        if endpoint.contains("mineru.net") || endpoint.contains("/api/v4") {
            let token = self.token.clone().unwrap_or_default();
            return parse_cloud_v4_with(endpoint, &token, source, work_dir, on_tick, cancel);
        }
        if cancel() {
            return Err(AppError::Cancelled);
        }
        on_tick(super::ParseTick {
            state: "running".into(),
            extracted_pages: None,
            total_pages: None,
        });
        self.parse_file(source, work_dir)
    }
}

pub fn parse_cloud_v4(
    endpoint: &str,
    token: &str,
    source: &Path,
    work_dir: &Path,
) -> AppResult<ParsedDocument> {
    parse_cloud_v4_with(endpoint, token, source, work_dir, &mut |_| {}, &|| false)
}

pub fn parse_cloud_v4_with(
    endpoint: &str,
    token: &str,
    source: &Path,
    work_dir: &Path,
    on_tick: &mut dyn FnMut(super::ParseTick),
    cancel: &dyn Fn() -> bool,
) -> AppResult<ParsedDocument> {
    if token.trim().is_empty() {
        return Err(AppError::msg(
            "Add a MinerU API key in Settings › Accounts, or switch to Mock mode.",
        ));
    }
    let base = normalize_cloud_base(&require_endpoint(endpoint, "MinerU")?);
    let client = blocking_client(Duration::from_secs(120))?;
    let file_name = source
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("document.pdf");
    let body = json!({
        "files": [{ "name": file_name, "data_id": file_name }],
        "model_version": "vlm",
        "enable_formula": true,
        "enable_table": true
    });
    let apply: Value = read_json(
        client
            .post(format!("{base}/api/v4/file-urls/batch"))
            .bearer_auth(token)
            .json(&body)
            .send()?,
    )?;
    if apply.get("code").and_then(|c| c.as_i64()).unwrap_or(-1) != 0 {
        return Err(AppError::msg(format!(
            "MinerU did not issue an upload URL: {}",
            apply.get("msg").and_then(|m| m.as_str()).unwrap_or("unknown error")
        )));
    }
    let batch_id = apply["data"]["batch_id"]
        .as_str()
        .ok_or_else(|| AppError::msg("MinerU response was missing batch_id."))?;
    let upload_url = apply["data"]["file_urls"]
        .as_array()
        .and_then(|a| a.first())
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::msg("MinerU response was missing a file upload URL."))?;
    let bytes = fs::read(source)?;
    ensure_success(client.put(upload_url).body(bytes).send()?)?;

    let zip_url = poll_batch(&client, &base, token, batch_id, file_name, on_tick, cancel)?;
    let zip_bytes = ensure_success(client.get(&zip_url).send()?)?.bytes()?;
    extract_zip_bytes(&zip_bytes, work_dir)?;
    load_parsed(work_dir)
}

fn poll_batch(
    client: &Client,
    base: &str,
    token: &str,
    batch_id: &str,
    file_name: &str,
    on_tick: &mut dyn FnMut(super::ParseTick),
    cancel: &dyn Fn() -> bool,
) -> AppResult<String> {
    let deadline = Instant::now() + Duration::from_secs(300);
    let started = Instant::now();
    loop {
        if cancel() {
            return Err(AppError::Cancelled);
        }
        let payload: Value = read_json(
            client
                .get(format!("{base}/api/v4/extract-results/batch/{batch_id}"))
                .bearer_auth(token)
                .send()?,
        )?;
        let results = payload["data"]["extract_result"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        if let Some(entry) = results.iter().find(|e| {
            e.get("file_name").and_then(|v| v.as_str()) == Some(file_name)
                || e.get("data_id").and_then(|v| v.as_str()) == Some(file_name)
        }).or_else(|| results.first())
        {
            let state = entry
                .get("state")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_lowercase();
            let progress = entry.get("extract_progress");
            on_tick(super::ParseTick {
                state: state.clone(),
                extracted_pages: progress
                    .and_then(|p| p.get("extracted_pages"))
                    .and_then(|v| v.as_u64())
                    .map(|v| v as u32),
                total_pages: progress
                    .and_then(|p| p.get("total_pages"))
                    .and_then(|v| v.as_u64())
                    .map(|v| v as u32),
            });
            if state == "done" {
                return entry
                    .get("full_zip_url")
                    .and_then(|u| u.as_str())
                    .map(|s| s.to_string())
                    .ok_or_else(|| AppError::msg("MinerU finished without a result zip."));
            }
            if state == "failed" {
                let err = entry
                    .get("err_msg")
                    .and_then(|s| s.as_str())
                    .unwrap_or("parse failed");
                return Err(AppError::msg(format!(
                    "MinerU could not parse this file. {err}"
                )));
            }
        }
        if Instant::now() > deadline {
            return Err(AppError::msg(
                "MinerU is still running after five minutes. Try again, or use a local endpoint.",
            ));
        }
        // Poll every 2 s for the first 30 s, then every 5 s. Sleep in short
        // slices so a cancel is noticed within a quarter second.
        let interval = if started.elapsed() < Duration::from_secs(30) { 2 } else { 5 };
        for _ in 0..(interval * 4) {
            if cancel() {
                return Err(AppError::Cancelled);
            }
            thread::sleep(Duration::from_millis(250));
        }
    }
}

fn parse_custom_local(
    endpoint: &str,
    token: Option<&str>,
    source: &Path,
    work_dir: &Path,
) -> AppResult<ParsedDocument> {
    let endpoint = require_endpoint(endpoint, "MinerU")?;
    let client = blocking_client(Duration::from_secs(300))?;
    let candidates = local_urls(&endpoint);
    let mut last_err = AppError::msg("The custom MinerU endpoint did not accept the file.");
    for url in candidates {
        match post_local(&client, &url, token, source) {
            Ok(bytes) => {
                if looks_like_zip(&bytes) {
                    extract_zip_bytes(&bytes, work_dir)?;
                    return load_parsed(work_dir);
                }
                if let Ok(value) = serde_json::from_slice::<Value>(&bytes) {
                    return parsed_from_json(value, work_dir);
                }
                last_err = AppError::msg("The custom MinerU endpoint returned an unknown payload.");
            }
            Err(err) => last_err = err,
        }
    }
    Err(last_err)
}

fn post_local(
    client: &Client,
    url: &str,
    token: Option<&str>,
    source: &Path,
) -> AppResult<Vec<u8>> {
    let file_name = source
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("document.pdf");
    let form = multipart::Form::new()
        .file("file", source)
        .map_err(|e| AppError::msg(e.to_string()))?
        .text("output_formats", "default")
        .text("return_images", "true");
    let mut req = client.post(url).multipart(form);
    if let Some(token) = token {
        if !token.is_empty() {
            req = req.bearer_auth(token);
        }
    }
    let response = ensure_success(req.send()?).map_err(|err| {
        AppError::msg(format!(
            "Custom MinerU endpoint {url} failed for {file_name}. {err}"
        ))
    })?;
    Ok(response.bytes()?.to_vec())
}

fn local_urls(endpoint: &str) -> Vec<String> {
    let trimmed = endpoint.trim_end_matches('/');
    if trimmed.ends_with("/file_parse") || trimmed.ends_with("/v1/file_parse") {
        return vec![trimmed.to_string()];
    }
    vec![
        format!("{trimmed}/v1/file_parse"),
        format!("{trimmed}/file_parse"),
    ]
}

fn parsed_from_json(value: Value, work_dir: &Path) -> AppResult<ParsedDocument> {
    fs::create_dir_all(work_dir.join("images"))?;
    let markdown = value
        .pointer("/results")
        .and_then(|r| r.as_object())
        .and_then(|m| m.values().next())
        .and_then(|v| v.get("md_content"))
        .and_then(|v| v.as_str())
        .or_else(|| value.get("md_content").and_then(|v| v.as_str()))
        .or_else(|| value.get("markdown").and_then(|v| v.as_str()))
        .unwrap_or("")
        .to_string();
    if markdown.is_empty() {
        return Err(AppError::msg(
            "The custom MinerU endpoint returned no Markdown. Check the endpoint path.",
        ));
    }
    fs::write(work_dir.join("full.md"), &markdown)?;
    let content = value
        .get("content_list")
        .cloned()
        .unwrap_or_else(|| json!([]));
    fs::write(
        work_dir.join("content_list.json"),
        serde_json::to_vec_pretty(&content)?,
    )?;
    Ok(ParsedDocument {
        markdown,
        content_json: content,
        extract_dir: work_dir.to_string_lossy().into(),
    })
}

pub fn extract_zip_bytes(bytes: &[u8], work_dir: &Path) -> AppResult<()> {
    fs::create_dir_all(work_dir)?;
    let mut archive = ZipArchive::new(Cursor::new(bytes.to_vec()))?;
    for i in 0..archive.len() {
        let mut file = archive.by_index(i)?;
        let name = file
            .enclosed_name()
            .ok_or_else(|| AppError::msg("MinerU zip contained an unsafe path."))?
            .to_owned();
        let dest = work_dir.join(name);
        if file.is_dir() {
            fs::create_dir_all(&dest)?;
        } else {
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out = File::create(&dest)?;
            copy(&mut file, &mut out)?;
        }
    }
    flatten_extract(work_dir)?;
    Ok(())
}

fn flatten_extract(work_dir: &Path) -> AppResult<()> {
    if work_dir.join("full.md").exists() || work_dir.join("markdown.md").exists() {
        return Ok(());
    }
    for entry in walkdir::WalkDir::new(work_dir).max_depth(3) {
        let entry = entry.map_err(|e| AppError::msg(e.to_string()))?;
        let name = entry.file_name().to_string_lossy();
        if name == "full.md" || name == "markdown.md" || name.ends_with("content_list.json") {
            if let Some(parent) = entry.path().parent() {
                if parent != work_dir {
                    copy_tree(parent, work_dir)?;
                    break;
                }
            }
        }
    }
    Ok(())
}

fn copy_tree(from: &Path, to: &Path) -> AppResult<()> {
    for entry in walkdir::WalkDir::new(from) {
        let entry = entry.map_err(|e| AppError::msg(e.to_string()))?;
        let rel = entry.path().strip_prefix(from).unwrap();
        let dest = to.join(rel);
        if entry.file_type().is_dir() {
            fs::create_dir_all(dest)?;
        } else {
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(entry.path(), dest)?;
        }
    }
    Ok(())
}

pub fn load_parsed(work_dir: &Path) -> AppResult<ParsedDocument> {
    let markdown_path = ["full.md", "markdown.md"]
        .iter()
        .map(|n| work_dir.join(n))
        .find(|p| p.exists())
        .ok_or_else(|| {
            AppError::msg("The MinerU result did not include Markdown. Check the source file.")
        })?;
    let markdown = fs::read_to_string(markdown_path)?;
    let json_path = find_content_json(work_dir);
    let content_json = if let Some(path) = json_path {
        serde_json::from_str(&fs::read_to_string(path)?)?
    } else {
        json!([])
    };
    Ok(ParsedDocument {
        markdown,
        content_json,
        extract_dir: work_dir.to_string_lossy().into(),
    })
}

fn find_content_json(work_dir: &Path) -> Option<PathBuf> {
    let direct = work_dir.join("content_list.json");
    if direct.exists() {
        return Some(direct);
    }
    walkdir::WalkDir::new(work_dir)
        .max_depth(3)
        .into_iter()
        .flatten()
        .map(|e| e.path().to_path_buf())
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.ends_with("content_list.json") || n == "structured_content.json")
                .unwrap_or(false)
        })
}

fn looks_like_zip(bytes: &[u8]) -> bool {
    bytes.len() >= 4 && bytes[0] == 0x50 && bytes[1] == 0x4b
}

fn normalize_cloud_base(endpoint: &str) -> String {
    let trimmed = endpoint.trim_end_matches('/');
    trimmed
        .trim_end_matches("/api/v4")
        .trim_end_matches("/api")
        .to_string()
}
