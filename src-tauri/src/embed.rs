use crate::adapters::embed::{
    default_endpoint_for, dimensions_for, provider_for, requires_key, LiveEmbedder,
};
use crate::adapters::mock::MockEmbedder;
use crate::adapters::EmbeddingProvider;
use crate::db::Library;
use crate::error::{AppError, AppResult};
use crate::keychain::{embedding_account, SecretStore};
use crate::models::QuestionRecord;
use regex::Regex;
use sha2::{Digest, Sha256};

const BATCH_SIZE: usize = 16;

pub fn embedding_text(lib: &Library, question: &QuestionRecord) -> AppResult<String> {
    let subject = lib
        .subjects()?
        .into_iter()
        .find(|s| s.id == question.subject_id)
        .map(|s| s.name)
        .unwrap_or_else(|| question.subject_code.clone());
    let tags = question.tags.join(" ");
    let stem = clean_stem(&question.stem_md);
    let mut captions: Vec<String> = question
        .images
        .iter()
        .filter_map(|img| img.caption.clone().or(img.alt_text.clone()))
        .filter(|c| !c.trim().is_empty())
        .collect();
    if let Some(stimulus_id) = question.stimulus_group_id {
        let stimulus = lib.load_stimulus(stimulus_id)?;
        for img in stimulus.images {
            if let Some(caption) = img.caption.or(img.alt_text) {
                if !caption.trim().is_empty() {
                    captions.push(caption);
                }
            }
        }
        captions.extend(markdown_captions(&stimulus.body_md));
    }
    captions.extend(markdown_captions(&question.stem_md));
    captions.sort();
    captions.dedup();
    Ok(format!(
        "{subject}\n{tags}\n{stem}\n{}",
        captions.join("\n")
    ))
}

pub fn clean_stem(stem: &str) -> String {
    let without_images = Regex::new(r"!\[[^\]]*\]\([^)]+\)")
        .unwrap()
        .replace_all(stem, " ");
    without_images
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn markdown_captions(markdown: &str) -> Vec<String> {
    Regex::new(r"!\[([^\]]*)\]\([^)]+\)")
        .unwrap()
        .captures_iter(markdown)
        .map(|c| c[1].trim().to_string())
        .filter(|c| !c.is_empty())
        .collect()
}

pub fn content_hash(text: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    hex::encode(hasher.finalize())
}

pub fn build_embedder(lib: &Library, secrets: &dyn SecretStore) -> AppResult<Box<dyn EmbeddingProvider>> {
    let mode = lib
        .get_setting("adapter_mode")?
        .unwrap_or_else(|| "mock".into());
    let model = active_model_name(lib)?;
    let dims = dimensions_for(&model);
    if mode == "mock" || model == "mock-embed" {
        return Ok(Box::new(MockEmbedder { dimensions: dims }));
    }
    let endpoint = lib
        .get_setting("embedding_endpoint")?
        .unwrap_or_else(|| default_endpoint_for(&model).into());
    let api_key = secrets
        .get_secret(embedding_account())?
        .unwrap_or_default();
    Ok(Box::new(LiveEmbedder {
        endpoint,
        model: model.clone(),
        api_key,
        dimensions: dims,
        requires_key: requires_key(&model, &lib.get_setting("embedding_endpoint")?.unwrap_or_else(|| default_endpoint_for(&model).into())),
    }))
}

pub fn active_model_name(lib: &Library) -> AppResult<String> {
    if let Some(id) = lib.get_setting("embedding_model_id")? {
        if let Ok(parsed) = id.parse::<i64>() {
            if let Some(name) = lib.embedding_model_name(parsed)? {
                return Ok(name);
            }
        }
    }
    Ok(lib
        .get_setting("embedding_model")?
        .unwrap_or_else(|| "mock-embed".into()))
}

pub fn embed_question(
    lib: &Library,
    secrets: &dyn SecretStore,
    question_id: i64,
) -> AppResult<()> {
    embed_questions(lib, secrets, &[question_id])
}

/// Import-time indexing (decision D2): embed a question even before approval.
/// Search still returns only approved questions.
pub fn embed_question_any_status(
    lib: &Library,
    secrets: &dyn SecretStore,
    question_id: i64,
) -> AppResult<()> {
    let question = lib.load_question(question_id)?;
    let embedder = build_embedder(lib, secrets)?;
    lib.ensure_embedding_space(embedder.dimensions(), embedder.model_name())?;
    let model_id = lib.embedding_model_id_for(embedder.model_name())?;
    let text = embedding_text(lib, &question)?;
    let hash = content_hash(&text);
    if lib.embedding_is_current(question_id, model_id, &hash)? {
        return Ok(());
    }
    let mut vectors = embedder.embed(&[text])?;
    let vector = vectors
        .pop()
        .ok_or_else(|| AppError::msg("The embedding adapter returned no vectors."))?;
    lib.store_embedding(question_id, model_id, &hash, &vector)?;
    Ok(())
}

pub fn embed_approved(lib: &Library, secrets: &dyn SecretStore) -> AppResult<usize> {
    let ids = lib.approved_question_ids()?;
    embed_questions(lib, secrets, &ids)?;
    Ok(ids.len())
}

pub fn embed_questions(
    lib: &Library,
    secrets: &dyn SecretStore,
    ids: &[i64],
) -> AppResult<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let embedder = build_embedder(lib, secrets)?;
    lib.ensure_embedding_space(embedder.dimensions(), embedder.model_name())?;
    let model_id = lib.embedding_model_id_for(embedder.model_name())?;
    let mut pending: Vec<(i64, String, String)> = Vec::new();
    for id in ids {
        let question = lib.load_question(*id)?;
        if question.status != "approved" {
            continue;
        }
        let text = embedding_text(lib, &question)?;
        let hash = content_hash(&text);
        if lib.embedding_is_current(*id, model_id, &hash)? {
            continue;
        }
        pending.push((*id, text, hash));
    }
    for chunk in pending.chunks(BATCH_SIZE) {
        let texts: Vec<String> = chunk.iter().map(|(_, text, _)| text.clone()).collect();
        let vectors = embedder.embed(&texts)?;
        if vectors.len() != chunk.len() {
            return Err(AppError::msg("The embedding adapter returned the wrong number of vectors."));
        }
        for ((id, _, hash), vector) in chunk.iter().zip(vectors.into_iter()) {
            lib.store_embedding(*id, model_id, hash, &vector)?;
        }
    }
    Ok(())
}

pub fn embed_query(lib: &Library, secrets: &dyn SecretStore, query: &str) -> AppResult<Vec<f32>> {
    embed_query_with_timeout(lib, secrets, query, std::time::Duration::from_secs(15))
}

pub fn embed_query_with_timeout(
    lib: &Library,
    secrets: &dyn SecretStore,
    query: &str,
    timeout: std::time::Duration,
) -> AppResult<Vec<f32>> {
    let mode = lib
        .get_setting("adapter_mode")?
        .unwrap_or_else(|| "mock".into());
    let model = active_model_name(lib)?;
    let dims = dimensions_for(&model);
    if mode == "mock" || model == "mock-embed" {
        let embedder = MockEmbedder { dimensions: dims };
        lib.ensure_embedding_space(embedder.dimensions(), embedder.model_name())?;
        let mut vectors = embedder.embed(&[query.to_string()])?;
        return vectors
            .pop()
            .ok_or_else(|| AppError::msg("The embedding adapter returned no query vector."));
    }
    let endpoint = lib
        .get_setting("embedding_endpoint")?
        .unwrap_or_else(|| default_endpoint_for(&model).into());
    let api_key = secrets
        .get_secret(embedding_account())?
        .unwrap_or_default();
    let live = LiveEmbedder {
        endpoint: endpoint.clone(),
        model: model.clone(),
        api_key,
        dimensions: dims,
        requires_key: requires_key(&model, &endpoint),
    };
    lib.ensure_embedding_space(live.dimensions(), live.model_name())?;
    let mut vectors = live.embed_with_timeout(&[query.to_string()], timeout)?;
    vectors
        .pop()
        .ok_or_else(|| AppError::msg("The embedding adapter returned no query vector."))
}

pub fn catalog() -> Vec<(&'static str, usize, &'static str)> {
    vec![
        ("mock-embed", 384, "local"),
        ("MiniLM local", 384, "local"),
        ("text-embedding-3-small", 1536, "remote"),
        ("bge-m3", 1024, "local"),
        ("nomic-embed-text", 768, "local"),
    ]
}

pub fn seed_models(lib: &Library) -> AppResult<()> {
    for (name, dims, provider) in catalog() {
        lib.upsert_embedding_model(name, dims as i64, provider)?;
    }
    let _ = provider_for("mock-embed");
    Ok(())
}
