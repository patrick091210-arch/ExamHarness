use super::{CandidateCard, ExamComposer, SelectionItem, SelectionResult};
use crate::error::{AppError, AppResult};
use crate::http::{blocking_client, chat_completions_url, is_local_endpoint, read_json, require_endpoint};
use crate::models::ExamBlueprint;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::time::Duration;

pub struct MockComposer;

impl ExamComposer for MockComposer {
    fn select(
        &self,
        blueprint: &ExamBlueprint,
        candidates: &[CandidateCard],
    ) -> AppResult<SelectionResult> {
        mock_select(blueprint, candidates)
    }

    fn repair(&self, source: &str, _log: &str) -> AppResult<String> {
        Ok(mock_repair(source))
    }
}

pub struct LiveComposer {
    pub endpoint: String,
    pub model: String,
    pub api_key: String,
}

impl ExamComposer for LiveComposer {
    fn select(
        &self,
        blueprint: &ExamBlueprint,
        candidates: &[CandidateCard],
    ) -> AppResult<SelectionResult> {
        if self.api_key.trim().is_empty() && !is_local_endpoint(&self.endpoint) {
            return Err(AppError::msg(
                "Add an LLM API key in Settings › Accounts, or switch to Mock mode.",
            ));
        }
        let endpoint = require_endpoint(&self.endpoint, "LLM")?;
        let client = blocking_client(Duration::from_secs(120))?;
        let url = chat_completions_url(&endpoint);
        let body = json!({
            "model": self.model,
            "response_format": {
                "type": "json_schema",
                "json_schema": {
                    "name": "exam_selection",
                    "strict": true,
                    "schema": {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["items", "coverage_notes"],
                        "properties": {
                            "items": {
                                "type": "array",
                                "items": {
                                    "type": "object",
                                    "additionalProperties": false,
                                    "required": ["question_id", "reason"],
                                    "properties": {
                                        "question_id": { "type": "integer" },
                                        "reason": { "type": "string" }
                                    }
                                }
                            },
                            "coverage_notes": { "type": "array", "items": { "type": "string" } }
                        }
                    }
                }
            },
            "messages": [
                {
                    "role": "system",
                    "content": "Select and order AP exam items. Keep stimulus groups together. Meet MCQ and FRQ counts. Prefer the requested units, difficulty, and figures. Return JSON only."
                },
                {
                    "role": "user",
                    "content": json!({ "blueprint": blueprint, "candidates": candidates }).to_string()
                }
            ]
        });
        let mut req = client.post(url).json(&body);
        if !self.api_key.trim().is_empty() {
            req = req.bearer_auth(self.api_key.trim());
        }
        let response: Value = read_json(req.send()?)?;
        let content = response["choices"][0]["message"]["content"]
            .as_str()
            .ok_or_else(|| AppError::msg("The LLM returned no exam selection."))?;
        serde_json::from_str(content).map_err(|e| {
            AppError::msg(format!("The LLM selection was not valid JSON. {e}"))
        })
    }

    fn repair(&self, source: &str, log: &str) -> AppResult<String> {
        if self.api_key.trim().is_empty() && !is_local_endpoint(&self.endpoint) {
            return Ok(mock_repair(source));
        }
        let endpoint = require_endpoint(&self.endpoint, "LLM")?;
        let client = blocking_client(Duration::from_secs(120))?;
        let url = chat_completions_url(&endpoint);
        let body = json!({
            "model": self.model,
            "messages": [
                {
                    "role": "system",
                    "content": "Repair this LaTeX exam so it compiles. Keep the questions, figures, and answers. Return only the full LaTeX source."
                },
                {
                    "role": "user",
                    "content": format!("Compile log:\n{log}\n\nSource:\n{source}")
                }
            ]
        });
        let mut req = client.post(url).json(&body);
        if !self.api_key.trim().is_empty() {
            req = req.bearer_auth(self.api_key.trim());
        }
        let response: Value = read_json(req.send()?)?;
        let content = response["choices"][0]["message"]["content"]
            .as_str()
            .ok_or_else(|| AppError::msg("The LLM returned no repaired LaTeX."))?;
        Ok(strip_fence(content))
    }
}

pub fn mock_select(
    blueprint: &ExamBlueprint,
    candidates: &[CandidateCard],
) -> AppResult<SelectionResult> {
    let mut remaining: Vec<CandidateCard> = candidates.to_vec();
    remaining.sort_by(|a, b| {
        score_candidate(blueprint, b)
            .partial_cmp(&score_candidate(blueprint, a))
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut selected = Vec::new();
    let mut used = HashSet::new();
    fill_kind(
        blueprint,
        &remaining,
        "mcq",
        blueprint.mcq_count,
        &mut selected,
        &mut used,
    );
    fill_kind(
        blueprint,
        &remaining,
        "frq",
        blueprint.frq_count,
        &mut selected,
        &mut used,
    );

    if blueprint.must_include_figures && !selected.iter().any(|c| c.has_figure) {
        if let Some(fig) = remaining.iter().find(|c| c.has_figure && !used.contains(&c.question_id)) {
            if let Some(group) = fig.stimulus_group_id {
                for sibling in remaining.iter().filter(|c| c.stimulus_group_id == Some(group)) {
                    if used.insert(sibling.question_id) {
                        selected.push(sibling.clone());
                    }
                }
            } else if used.insert(fig.question_id) {
                selected.push(fig.clone());
            }
        }
    }

    selected.sort_by(|a, b| match (a.kind.as_str(), b.kind.as_str()) {
        ("mcq", "frq") => std::cmp::Ordering::Less,
        ("frq", "mcq") => std::cmp::Ordering::Greater,
        _ => a
            .stimulus_group_id
            .cmp(&b.stimulus_group_id)
            .then(a.question_id.cmp(&b.question_id)),
    });

    if selected.is_empty() {
        return Err(AppError::msg(
            "题库里没有符合这份要求的已入库题目。先核对并入库，或放宽单元和难度。",
        ));
    }

    let items = selected
        .iter()
        .map(|card| SelectionItem {
            question_id: card.question_id,
            reason: reason_for(blueprint, card),
        })
        .collect();
    let mut notes = Vec::new();
    if blueprint.must_include_figures {
        notes.push("至少保留了一道带图的题。".into());
    }
    if blueprint.exclude_recent {
        notes.push(format!(
            "已排除 {} 年及以后的题目。",
            blueprint.recent_year_cutoff
        ));
    }
    Ok(SelectionResult {
        items,
        coverage_notes: notes,
    })
}

fn fill_kind(
    blueprint: &ExamBlueprint,
    remaining: &[CandidateCard],
    kind: &str,
    need: i64,
    selected: &mut Vec<CandidateCard>,
    used: &mut HashSet<i64>,
) {
    if need <= 0 {
        return;
    }
    let mut filled = selected.iter().filter(|c| c.kind == kind).count() as i64;
    for card in remaining.iter().filter(|c| c.kind == kind) {
        if filled >= need {
            break;
        }
        if used.contains(&card.question_id) {
            continue;
        }
        if let Some(group) = card.stimulus_group_id {
            let siblings: Vec<_> = remaining
                .iter()
                .filter(|c| c.stimulus_group_id == Some(group))
                .cloned()
                .collect();
            let extra = siblings
                .iter()
                .filter(|c| c.kind == kind && !used.contains(&c.question_id))
                .count() as i64;
            if extra == 0 {
                continue;
            }
            for sibling in siblings {
                if used.insert(sibling.question_id) {
                    if sibling.kind == kind {
                        filled += 1;
                    }
                    selected.push(sibling);
                }
            }
        } else {
            used.insert(card.question_id);
            selected.push(card.clone());
            filled += 1;
        }
        let _ = blueprint;
    }
}

fn score_candidate(blueprint: &ExamBlueprint, card: &CandidateCard) -> f32 {
    let mut score = 0.0;
    if let Some(unit) = &card.unit {
        if blueprint.units.iter().any(|u| u == unit) {
            score += 3.0;
        }
    }
    if let (Some(want), Some(have)) = (blueprint.difficulty, card.difficulty) {
        score += 2.0 - (want - have).abs() as f32 * 0.4;
    }
    if blueprint.must_include_figures && card.has_figure {
        score += 2.5;
    }
    if card.stimulus_group_id.is_some() {
        score += 0.4;
    }
    score
}

fn reason_for(blueprint: &ExamBlueprint, card: &CandidateCard) -> String {
    let mut parts = Vec::new();
    parts.push(if card.kind == "frq" {
        "简答题".into()
    } else {
        "选择题".into()
    });
    if let Some(unit) = &card.unit {
        if blueprint.units.is_empty() || blueprint.units.iter().any(|u| u == unit) {
            parts.push(format!("覆盖第 {unit} 单元"));
        }
    }
    if let Some(diff) = card.difficulty {
        parts.push(format!("难度 {diff}"));
    }
    if card.has_figure {
        parts.push("带图".into());
    }
    if card.stimulus_group_id.is_some() {
        parts.push("与共享材料一起保留".into());
    }
    parts.join("; ")
}

pub fn mock_repair(source: &str) -> String {
    let mut out = source.replace('\u{0000}', "");
    if !out.contains("\\documentclass") {
        out = format!("\\documentclass{{article}}\n\\begin{{document}}\n{out}\n\\end{{document}}\n");
    }
    if out.matches('$').count() % 2 == 1 {
        out.push('$');
    }
    out = balance_braces(&out);
    out = out.replace(
        "\\includegraphics{",
        "\\includegraphics[width=0.85\\textwidth,keepaspectratio]{",
    );
    // A missing closing brace on \dfrac is a common sample break.
    if out.contains("\\dfrac{1}{2") && !out.contains("\\dfrac{1}{2}") {
        out = out.replace("\\dfrac{1}{2", "\\dfrac{1}{2}");
    }
    out
}

fn balance_braces(source: &str) -> String {
    let mut depth = 0i32;
    for ch in source.chars() {
        if ch == '{' {
            depth += 1;
        } else if ch == '}' {
            depth -= 1;
        }
    }
    let mut out = source.to_string();
    while depth > 0 {
        out.push('}');
        depth -= 1;
    }
    out
}

fn strip_fence(text: &str) -> String {
    let trimmed = text.trim();
    if let Some(rest) = trimmed.strip_prefix("```") {
        let rest = rest
            .strip_prefix("latex")
            .or_else(|| rest.strip_prefix("tex"))
            .unwrap_or(rest);
        rest.trim()
            .strip_suffix("```")
            .unwrap_or(rest)
            .trim()
            .to_string()
    } else {
        trimmed.to_string()
    }
}
