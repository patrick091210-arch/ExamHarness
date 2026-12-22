use crate::db::Library;
use crate::embed::embed_query;
use crate::error::AppResult;
use crate::keychain::SecretStore;
use crate::models::{BankSearchQuery, QuestionRecord, SearchHit};
use std::collections::{HashMap, HashSet};

const RRF_K: f32 = 60.0;
/// sqlite-vec rejects KNN queries with k above 4096.
const MAX_KNN_K: usize = 4096;

pub fn search_bank(
    lib: &Library,
    secrets: &dyn SecretStore,
    query: &BankSearchQuery,
) -> AppResult<Vec<SearchHit>> {
    let candidates = lib.filtered_approved_ids(query)?;
    if candidates.is_empty() {
        return Ok(Vec::new());
    }
    let text = query.query.trim();
    let mode = query
        .mode
        .clone()
        .or(lib.get_setting("search_mode")?)
        .unwrap_or_else(|| "hybrid".into());

    let ranked_ids: Vec<(i64, f32, Option<f32>, Option<f32>)> = if text.is_empty() {
        candidates
            .iter()
            .copied()
            .map(|id| (id, 0.0, None, None))
            .collect()
    } else {
        match mode.as_str() {
            "fts" => keyword_rank(lib, text, &candidates)?,
            "vector" => vector_rank(lib, secrets, text, &candidates)?,
            _ => hybrid_rank(lib, secrets, text, &candidates)?,
        }
    };

    let mut hits = Vec::new();
    for (id, score, keyword, vector) in ranked_ids {
        let question = lib.load_question(id)?;
        hits.push(SearchHit {
            question,
            score,
            keyword_score: keyword,
            vector_score: vector,
        });
    }
    if text.is_empty() {
        sort_hits(&mut hits, query.sort.as_deref(), query.sort_dir.as_deref());
    }
    Ok(hits)
}

pub fn similar_questions(
    lib: &Library,
    secrets: &dyn SecretStore,
    question_id: i64,
    limit: usize,
) -> AppResult<Vec<SearchHit>> {
    let question = lib.load_question(question_id)?;
    let query = BankSearchQuery {
        query: String::new(),
        subject_id: None,
        unit: None,
        kind: None,
        has_image: None,
        difficulty: None,
        mode: Some("vector".into()),
        sort: None,
        sort_dir: None,
    };
    let mut candidates = lib.filtered_approved_ids(&query)?;
    candidates.retain(|id| *id != question_id);
    if candidates.is_empty() {
        return Ok(Vec::new());
    }
    // Fast path: reuse the already stored vector in sqlite-vec so clicking rows
    // in Question Bank never stalls on a remote embedding request.
    let mut ranked = if let Some(stored_vec) = lib.load_question_embedding(question_id)? {
        vector_rank_for_vector(lib, &stored_vec, &candidates)?
    } else {
        let text = crate::embed::embedding_text(lib, &question)?;
        vector_rank(lib, secrets, &text, &candidates)?
    };
    ranked.truncate(limit.max(1));
    let mut hits = Vec::new();
    for (id, score, keyword, vector) in ranked {
        hits.push(SearchHit {
            question: lib.load_question(id)?,
            score,
            keyword_score: keyword,
            vector_score: vector,
        });
    }
    Ok(hits)
}

fn keyword_rank(
    lib: &Library,
    text: &str,
    candidates: &[i64],
) -> AppResult<Vec<(i64, f32, Option<f32>, Option<f32>)>> {
    let allowed: HashSet<i64> = candidates.iter().copied().collect();
    let mut fts = lib.fts_search(text)?;
    fts.retain(|(id, _)| allowed.contains(id));
    fts.sort_by(|a, b| {
        let a_stem = stem_match_count(lib, a.0, text);
        let b_stem = stem_match_count(lib, b.0, text);
        b_stem
            .cmp(&a_stem)
            .then_with(|| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
    });
    let mut out = Vec::new();
    for (rank, (id, score)) in fts.into_iter().enumerate() {
        out.push((id, 1.0 / (RRF_K + rank as f32 + 1.0), Some(score), None));
    }
    Ok(out)
}

fn stem_match_count(lib: &Library, id: i64, query: &str) -> usize {
    let Ok(question) = lib.load_question(id) else {
        return 0;
    };
    let stem = question.stem_md.to_lowercase();
    query
        .split_whitespace()
        .filter(|token| {
            let cleaned: String = token
                .chars()
                .filter(|c| c.is_alphanumeric())
                .collect::<String>()
                .to_lowercase();
            cleaned.len() > 2 && stem.contains(&cleaned)
        })
        .count()
}

fn vector_rank(
    lib: &Library,
    secrets: &dyn SecretStore,
    text: &str,
    candidates: &[i64],
) -> AppResult<Vec<(i64, f32, Option<f32>, Option<f32>)>> {
    let vector = embed_query(lib, secrets, text)?;
    vector_rank_for_vector(lib, &vector, candidates)
}

fn vector_rank_for_vector(
    lib: &Library,
    vector: &[f32],
    candidates: &[i64],
) -> AppResult<Vec<(i64, f32, Option<f32>, Option<f32>)>> {
    let allowed: HashSet<i64> = candidates.iter().copied().collect();
    // The KNN runs over every stored vector before the filter, so k must cover the
    // whole table or filtered candidates fall outside the global top k.
    let stored = usize::try_from(lib.embedding_count()?).unwrap_or(0);
    let k = stored.max(candidates.len()).clamp(1, MAX_KNN_K);
    let knn = lib.vec_search(vector, k)?;
    let mut out = Vec::new();
    for (rank, (id, distance)) in knn.into_iter().enumerate() {
        if allowed.contains(&id) {
            let similarity = 1.0 / (1.0 + distance.max(0.0));
            out.push((
                id,
                1.0 / (RRF_K + rank as f32 + 1.0),
                None,
                Some(similarity),
            ));
        }
    }
    Ok(out)
}

fn hybrid_rank(
    lib: &Library,
    secrets: &dyn SecretStore,
    text: &str,
    candidates: &[i64],
) -> AppResult<Vec<(i64, f32, Option<f32>, Option<f32>)>> {
    let keyword = keyword_rank(lib, text, candidates)?;
    let vector = match vector_rank(lib, secrets, text, candidates) {
        Ok(rows) => rows,
        Err(_) => Vec::new(),
    };
    let mut scores: HashMap<i64, (f32, Option<f32>, Option<f32>)> = HashMap::new();
    for (id, score, kw, _) in keyword {
        scores.insert(id, (score, kw, None));
    }
    for (id, score, _, vec) in vector {
        scores
            .entry(id)
            .and_modify(|entry| {
                entry.0 += score;
                entry.2 = vec;
            })
            .or_insert((score, None, vec));
    }
    let mut ranked: Vec<(i64, f32, Option<f32>, Option<f32>)> = scores
        .into_iter()
        .map(|(id, (score, kw, vec))| (id, score, kw, vec))
        .collect();
    ranked.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                b.3.partial_cmp(&a.3)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| a.0.cmp(&b.0))
    });
    Ok(ranked)
}

fn sort_hits(hits: &mut [SearchHit], sort: Option<&str>, dir: Option<&str>) {
    let desc = dir.unwrap_or("desc") != "asc";
    hits.sort_by(|a, b| {
        let ord = match sort.unwrap_or("id") {
            "kind" => a.question.kind.cmp(&b.question.kind),
            "unit" => a
                .question
                .unit
                .clone()
                .unwrap_or_default()
                .cmp(&b.question.unit.clone().unwrap_or_default()),
            "difficulty" => a.question.difficulty.cmp(&b.question.difficulty),
            "status" => a.question.status.cmp(&b.question.status),
            "stem" => a.question.stem_md.cmp(&b.question.stem_md),
            _ => a.question.id.cmp(&b.question.id),
        };
        if desc {
            ord.reverse()
        } else {
            ord
        }
    });
}

pub fn attach_hit_images(lib: &Library, hits: &mut [SearchHit]) {
    for hit in hits.iter_mut() {
        crate::images::attach_data_urls(lib, &mut hit.question.images);
    }
}

#[allow(dead_code)]
fn _keep_question_record(_: &QuestionRecord) {}
