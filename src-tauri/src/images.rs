use crate::db::Library;
use crate::error::AppResult;
use crate::models::ImageAsset;
use base64::Engine;
use regex::Regex;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

const LOW_RES_WIDTH: u32 = 400;
const LOW_RES_HEIGHT: u32 = 300;

pub fn image_ref_regex() -> Regex {
    Regex::new(r"!\[[^\]]*\]\(([^)]+)\)").expect("image regex")
}

pub fn collect_image_refs(markdown: &str) -> Vec<(String, String)> {
    let re = image_ref_regex();
    let alt_re = Regex::new(r"!\[([^\]]*)\]\(([^)]+)\)").unwrap();
    alt_re
        .captures_iter(markdown)
        .map(|c| (c[1].to_string(), c[2].trim().to_string()))
        .chain(re.captures_iter(markdown).filter_map(|_| None))
        .collect()
}

pub fn rewrite_image_paths(markdown: &str, mapping: &[(String, i64)]) -> String {
    let mut out = markdown.to_string();
    for (original, id) in mapping {
        let stable = format!("apforge://image/{id}");
        out = out.replace(&format!("({original})"), &format!("({stable})"));
    }
    out
}

pub fn mime_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase()
        .as_str()
    {
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => "image/png",
    }
}

pub fn inspect_image(path: &Path) -> (Option<u32>, Option<u32>) {
    image::image_dimensions(path).ok().map(|(w, h)| (Some(w), Some(h))).unwrap_or((None, None))
}

pub fn is_low_resolution(width: Option<u32>, height: Option<u32>) -> bool {
    matches!((width, height), (Some(w), Some(h)) if w < LOW_RES_WIDTH || h < LOW_RES_HEIGHT)
}

pub fn sha256_file(path: &Path) -> AppResult<String> {
    let bytes = fs::read(path)?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    Ok(hex::encode(hasher.finalize()))
}

pub fn resolve_extract_image(extract_dir: &Path, reference: &str) -> PathBuf {
    let cleaned = reference.trim().trim_start_matches("./");
    let direct = extract_dir.join(cleaned);
    if direct.exists() {
        return direct;
    }
    let name = Path::new(cleaned)
        .file_name()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(cleaned));
    let in_images = extract_dir.join("images").join(&name);
    if in_images.exists() {
        return in_images;
    }
    direct
}

pub struct PreparedImage {
    pub original_ref: String,
    pub alt: String,
    pub source_path: PathBuf,
    pub missing: bool,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub low_resolution: bool,
}

pub fn prepare_refs(extract_dir: &Path, markdown: &str) -> Vec<PreparedImage> {
    collect_image_refs(markdown)
        .into_iter()
        .map(|(alt, original_ref)| {
            if original_ref.starts_with("apforge://image/") {
                return PreparedImage {
                    original_ref,
                    alt,
                    source_path: PathBuf::new(),
                    missing: false,
                    width: None,
                    height: None,
                    low_resolution: false,
                };
            }
            let source_path = resolve_extract_image(extract_dir, &original_ref);
            let missing = !source_path.exists();
            let (width, height) = if missing {
                (None, None)
            } else {
                inspect_image(&source_path)
            };
            PreparedImage {
                original_ref,
                alt,
                source_path,
                missing,
                width,
                height,
                low_resolution: is_low_resolution(width, height),
            }
        })
        .collect()
}

pub fn persist_question_images(
    lib: &Library,
    question_id: i64,
    question_uuid: &str,
    extract_dir: &Path,
    markdown: &str,
    role: &str,
) -> AppResult<(String, Vec<String>)> {
    let prepared = prepare_refs(extract_dir, markdown);
    let dest_dir = lib
        .root
        .join("assets")
        .join("questions")
        .join(question_uuid);
    fs::create_dir_all(&dest_dir)?;
    lib.clear_question_images(question_id)?;
    let mut mapping = Vec::new();
    let mut flags = Vec::new();
    for (idx, item) in prepared.iter().enumerate() {
        if let Some(existing_id) = item
            .original_ref
            .strip_prefix("apforge://image/")
            .and_then(|s| s.parse::<i64>().ok())
        {
            if let Some((rel_path, width, height)) = load_image_meta(lib, existing_id)? {
                let missing =
                    rel_path.starts_with("missing/") || !lib.root.join(&rel_path).exists();
                if missing {
                    flags.push(format!("Missing image: {}", rel_path));
                } else if is_low_resolution(width.map(|v| v as u32), height.map(|v| v as u32)) {
                    flags.push(format!(
                        "Low-resolution image: {} ({}×{})",
                        rel_path,
                        width.unwrap_or(0),
                        height.unwrap_or(0)
                    ));
                }
                lib.link_question_image(question_id, existing_id, role, idx as i64)?;
            } else {
                flags.push(format!("Missing image: {}", item.original_ref));
            }
            continue;
        }
        if item.missing {
            flags.push(format!("Missing image: {}", item.original_ref));
            let image_id = lib.upsert_image(
                &format!("missing:{}", item.original_ref),
                &format!("missing/{}", item.original_ref),
                "application/octet-stream",
                None,
                None,
                if item.alt.is_empty() {
                    None
                } else {
                    Some(item.alt.as_str())
                },
            )?;
            lib.link_question_image(question_id, image_id, role, idx as i64)?;
            continue;
        }
        if item.low_resolution {
            flags.push(format!(
                "Low-resolution image: {} ({}×{})",
                item.original_ref,
                item.width.unwrap_or(0),
                item.height.unwrap_or(0)
            ));
        }
        let sha = sha256_file(&item.source_path)?;
        let image_id = if let Some((existing_id, rel_path)) = find_existing_image_by_sha(lib, &sha)?
        {
            if lib.root.join(&rel_path).exists() {
                existing_id
            } else {
                let file_name = item
                    .source_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("image.png");
                let dest = dest_dir.join(file_name);
                fs::copy(&item.source_path, &dest)?;
                existing_id
            }
        } else {
            let file_name = item
                .source_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("image.png");
            let dest = dest_dir.join(file_name);
            fs::copy(&item.source_path, &dest)?;
            let rel_path = format!("assets/questions/{question_uuid}/{file_name}");
            lib.upsert_image(
                &sha,
                &rel_path,
                mime_for(&dest),
                item.width.map(|v| v as i64),
                item.height.map(|v| v as i64),
                if item.alt.is_empty() {
                    None
                } else {
                    Some(item.alt.as_str())
                },
            )?
        };
        lib.link_question_image(question_id, image_id, role, idx as i64)?;
        mapping.push((item.original_ref.clone(), image_id));
    }
    Ok((rewrite_image_paths(markdown, &mapping), flags))
}

fn load_image_meta(
    lib: &Library,
    image_id: i64,
) -> AppResult<Option<(String, Option<i64>, Option<i64>)>> {
    lib.conn
        .query_row(
            "SELECT rel_path, width, height FROM images WHERE id = ?1",
            rusqlite::params![image_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional_compat()
}

fn find_existing_image_by_sha(lib: &Library, sha: &str) -> AppResult<Option<(i64, String)>> {
    lib.conn
        .query_row(
            "SELECT id, rel_path FROM images WHERE sha256 = ?1",
            rusqlite::params![sha],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional_compat()
}

pub fn persist_stimulus_images(
    lib: &Library,
    stimulus_id: i64,
    owner_uuid: &str,
    extract_dir: &Path,
    markdown: &str,
) -> AppResult<(String, Vec<String>)> {
    let prepared = prepare_refs(extract_dir, markdown);
    let dest_dir = lib
        .root
        .join("assets")
        .join("questions")
        .join(owner_uuid);
    fs::create_dir_all(&dest_dir)?;
    let mut mapping = Vec::new();
    let mut flags = Vec::new();
    for (idx, item) in prepared.iter().enumerate() {
        if let Some(existing_id) = item
            .original_ref
            .strip_prefix("apforge://image/")
            .and_then(|s| s.parse::<i64>().ok())
        {
            lib.link_stimulus_image(stimulus_id, existing_id, idx as i64)?;
            continue;
        }
        if item.missing {
            flags.push(format!("Missing image: {}", item.original_ref));
            let image_id = lib.upsert_image(
                &format!("missing:{}", item.original_ref),
                &format!("missing/{}", item.original_ref),
                "application/octet-stream",
                None,
                None,
                if item.alt.is_empty() {
                    None
                } else {
                    Some(item.alt.as_str())
                },
            )?;
            lib.link_stimulus_image(stimulus_id, image_id, idx as i64)?;
            continue;
        }
        if item.low_resolution {
            flags.push(format!("Low-resolution image: {}", item.original_ref));
        }
        let sha = sha256_file(&item.source_path)?;
        let image_id = if let Some((existing_id, rel_path)) = find_existing_image_by_sha(lib, &sha)?
        {
            if lib.root.join(&rel_path).exists() {
                existing_id
            } else {
                let file_name = item
                    .source_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("image.png");
                let dest = dest_dir.join(file_name);
                fs::copy(&item.source_path, &dest)?;
                existing_id
            }
        } else {
            let file_name = item
                .source_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("image.png");
            let dest = dest_dir.join(file_name);
            fs::copy(&item.source_path, &dest)?;
            let rel_path = format!("assets/questions/{owner_uuid}/{file_name}");
            lib.upsert_image(
                &sha,
                &rel_path,
                mime_for(&dest),
                item.width.map(|v| v as i64),
                item.height.map(|v| v as i64),
                if item.alt.is_empty() {
                    None
                } else {
                    Some(item.alt.as_str())
                },
            )?
        };
        lib.link_stimulus_image(stimulus_id, image_id, idx as i64)?;
        mapping.push((item.original_ref.clone(), image_id));
    }
    Ok((rewrite_image_paths(markdown, &mapping), flags))
}

pub fn attach_data_urls(lib: &Library, images: &mut [ImageAsset]) {
    attach_data_urls_from_root(&lib.root, images);
}

/// Attaches base64 data URLs without needing a live SQLite connection or lock.
pub fn attach_data_urls_from_root(root: &Path, images: &mut [ImageAsset]) {
    for image in images.iter_mut() {
        let path = root.join(&image.rel_path);
        if let Ok(bytes) = fs::read(&path) {
            let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
            image.data_url = Some(format!("data:{};base64,{b64}", image.mime));
            image.missing = false;
        } else {
            image.missing = true;
        }
    }
}

pub fn library_image_data_url(lib: &Library, image_id: i64) -> AppResult<Option<String>> {
    let row: Option<(String, String)> = lib
        .conn
        .query_row(
            "SELECT rel_path, mime FROM images WHERE id = ?1",
            rusqlite::params![image_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional_compat()?;
    if let Some((rel, mime)) = row {
        let path = lib.root.join(rel);
        if let Ok(bytes) = fs::read(path) {
            let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
            return Ok(Some(format!("data:{mime};base64,{b64}")));
        }
    }
    Ok(None)
}

trait OptionalCompat<T> {
    fn optional_compat(self) -> AppResult<Option<T>>;
}

impl<T> OptionalCompat<T> for rusqlite::Result<T> {
    fn optional_compat(self) -> AppResult<Option<T>> {
        match self {
            Ok(v) => Ok(Some(v)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }
}
