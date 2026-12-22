use crate::adapters::composer::{LiveComposer, MockComposer};
use crate::adapters::{CandidateCard, ExamComposer};
use crate::db::Library;
use crate::embed::embed_approved;
use crate::error::{AppError, AppResult};
use crate::keychain::{llm_account, SecretStore};
use crate::models::*;
use crate::search::search_bank;
use std::collections::{HashMap, HashSet};

pub fn parse_request(lib: &Library, text: &str, structured: Option<ExamBlueprint>) -> AppResult<ExamBlueprint> {
    if let Some(mut blueprint) = structured {
        if blueprint.title.trim().is_empty() {
            blueprint.title = default_title(&blueprint);
        }
        if blueprint.recent_year_cutoff == 0 {
            blueprint.recent_year_cutoff = 2024;
        }
        blueprint.request_text = Some(text.to_string()).filter(|s| !s.trim().is_empty());
        return Ok(blueprint);
    }
    parse_natural_language(lib, text)
}

pub fn parse_natural_language(lib: &Library, text: &str) -> AppResult<ExamBlueprint> {
    let lower = text.to_lowercase();
    let subjects = lib.subjects()?;
    let mut subject_code = lib
        .get_setting("default_subject_id")?
        .and_then(|id| id.parse::<i64>().ok())
        .and_then(|id| subjects.iter().find(|s| s.id == id).map(|s| s.code.clone()))
        .unwrap_or_else(|| "CALC_BC".into());
    for subject in &subjects {
        let name = subject.name.to_lowercase();
        let code = subject.code.to_lowercase().replace('_', " ");
        if lower.contains(&name) || lower.contains(&code) || lower.contains(&subject.code.to_lowercase()) {
            subject_code = subject.code.clone();
            break;
        }
    }
    if lower.contains("calculus bc") || lower.contains("calc bc") || lower.contains("微积分 bc") || lower.contains("微积分bc") {
        subject_code = "CALC_BC".into();
    } else if lower.contains("calculus ab") || lower.contains("calc ab") || lower.contains("微积分 ab") || lower.contains("微积分ab") {
        subject_code = "CALC_AB".into();
    } else if lower.contains("物理 c 力学") || lower.contains("物理c力学") {
        subject_code = "PHYSICS_C_MECH".into();
    } else if lower.contains("物理 c 电磁") || lower.contains("电磁") {
        subject_code = "PHYSICS_C_EM".into();
    } else if lower.contains("物理 1") || lower.contains("物理1") {
        subject_code = "PHYSICS_1".into();
    } else if lower.contains("化学") {
        subject_code = "CHEM".into();
    } else if lower.contains("生物") {
        subject_code = "BIO".into();
    } else if lower.contains("美国史") || lower.contains("美国历史") {
        subject_code = "US_HISTORY".into();
    } else if lower.contains("英语语言") {
        subject_code = "ENG_LANG".into();
    } else if lower.contains("统计") {
        subject_code = "STATS".into();
    }

    let mut units = Vec::new();
    for token in lower.split(|c: char| !c.is_ascii_alphanumeric()) {
        if token.chars().all(|c| c.is_ascii_digit()) && !token.is_empty() && token.len() <= 2 {
            if lower.contains(&format!("unit {token}")) || lower.contains(&format!("units {token}")) {
                units.push(token.to_string());
            }
        }
    }
    if units.is_empty() {
        if let Some(idx) = lower.find("unit") {
            let rest = &lower[idx + 4..];
            for part in rest.split(|c: char| c == ',' || c == ' ' || c == '/') {
                if part.chars().all(|c| c.is_ascii_digit()) && !part.is_empty() && part.len() <= 2 {
                    units.push(part.to_string());
                } else if !units.is_empty() && !part.is_empty() && part != "and" {
                    break;
                }
            }
        }
    }
    if units.is_empty() {
        if let Ok(re) = regex::Regex::new(r"第\s*([0-9、,，\s]+)\s*单元") {
            if let Some(cap) = re.captures(text) {
                for part in cap[1].split(|c: char| !c.is_ascii_digit()) {
                    if !part.is_empty() && part.len() <= 2 {
                        units.push(part.to_string());
                    }
                }
            }
        }
    }
    units.sort();
    units.dedup();

    let mcq_count = capture_count(
        &lower,
        &["mcq", "multiple choice", "multiple-choice", "道选择题", "选择题"],
        true,
    )
    .unwrap_or(2);
    let frq_count = capture_count(
        &lower,
        &["frq", "free response", "free-response", "道简答题", "道大题", "简答题", "大题"],
        true,
    )
    .unwrap_or(1);
    let difficulty = capture_count(&lower, &["difficulty", "难度"], false).or_else(|| {
        if text.contains("偏难") || text.contains("较难") {
            Some(4)
        } else if text.contains("容易") || text.contains("简单") {
            Some(2)
        } else if text.contains("中等") {
            Some(3)
        } else {
            None
        }
    });
    let time_limit_minutes =
        capture_count(&lower, &["minute", "minutes", "min", "分钟"], true);
    let must_include_figures = lower.contains("figure")
        || lower.contains("graph")
        || lower.contains("diagram")
        || lower.contains("image")
        || text.contains("有图")
        || text.contains("带图")
        || text.contains("配图");
    let exclude_recent = lower.contains("exclude recent")
        || lower.contains("no recent")
        || lower.contains("not recent")
        || lower.contains("older items")
        || text.contains("排除最近")
        || text.contains("不用最近")
        || text.contains("不要最近");

    let mut blueprint = ExamBlueprint {
        title: String::new(),
        subject_code,
        units,
        mcq_count: mcq_count.max(0),
        frq_count: frq_count.max(0),
        difficulty,
        time_limit_minutes,
        must_include_figures,
        exclude_recent,
        recent_year_cutoff: 2024,
        request_text: Some(text.to_string()),
    };
    if blueprint.mcq_count == 0 && blueprint.frq_count == 0 {
        blueprint.mcq_count = 2;
        blueprint.frq_count = 1;
    }
    blueprint.title = default_title(&blueprint);
    Ok(blueprint)
}

/// Reads the number written next to a label ("2 MCQ", "difficulty 3", "MCQ: 4").
/// Only a number directly adjacent to the label counts, so "1 FRQ, difficulty 3"
/// does not read the FRQ count as the difficulty.
fn capture_count(text: &str, labels: &[&str], number_first: bool) -> Option<i64> {
    for label in labels {
        for (idx, _) in text.match_indices(label) {
            let before = text[..idx].trim_end();
            let digits_before = before.len()
                - before
                    .trim_end_matches(|c: char| c.is_ascii_digit())
                    .len();
            let before_num = before[before.len() - digits_before..].parse().ok();
            let after = text[idx + label.len()..]
                .trim_start()
                .trim_start_matches([':', '='])
                .trim_start();
            let digits_after = after.len()
                - after
                    .trim_start_matches(|c: char| c.is_ascii_digit())
                    .len();
            let after_num = after[..digits_after].parse().ok();
            let found = if number_first {
                before_num.or(after_num)
            } else {
                after_num.or(before_num)
            };
            if found.is_some() {
                return found;
            }
        }
    }
    None
}

fn default_title(blueprint: &ExamBlueprint) -> String {
    // Keep exam titles in ASCII/English so every TeX engine (Tectonic,
    // pdflatex, XeLaTeX) renders them reliably without requiring CJK fonts.
    let subject = match blueprint.subject_code.as_str() {
        "CALC_BC" => "AP Calculus BC",
        "CALC_AB" => "AP Calculus AB",
        "PHYSICS_C_MECH" => "AP Physics C: Mechanics",
        "PHYSICS_C_EM" => "AP Physics C: E&M",
        "PHYSICS_1" => "AP Physics 1",
        "CHEM" => "AP Chemistry",
        "BIO" => "AP Biology",
        "US_HISTORY" => "AP US History",
        "ENG_LANG" => "AP English Language",
        "STATS" => "AP Statistics",
        other => other,
    };
    if blueprint.units.is_empty() {
        format!("{subject} Practice Exam")
    } else {
        format!("{subject} -- Unit {} Practice Exam", blueprint.units.join(", "))
    }
}

pub fn compose_exam(
    lib: &Library,
    secrets: &dyn SecretStore,
    request: &ComposeRequest,
) -> AppResult<ExamRecord> {
    embed_approved(lib, secrets)?;
    let text = request.request_text.clone().unwrap_or_default();
    let blueprint = parse_request(lib, &text, request.blueprint.clone())?;
    let subject_id = lib.subject_id_for_code(&blueprint.subject_code).ok();
    let template = match (blueprint.mcq_count > 0, blueprint.frq_count > 0) {
        (true, true) => "mixed",
        (false, true) => "ap_frq",
        _ => "ap_mcq",
    };
    let candidates = retrieve_candidates(lib, secrets, &blueprint)?;
    let composer = build_composer(lib, secrets)?;
    let selection = composer.select(&blueprint, &candidates)?;
    let candidate_ids: HashSet<i64> = candidates.iter().map(|c| c.question_id).collect();
    let mut chosen = Vec::new();
    let mut seen = HashSet::new();
    let mut ignored = 0usize;
    for item in selection.items {
        if !candidate_ids.contains(&item.question_id) {
            ignored += 1;
            continue;
        }
        if seen.insert(item.question_id) {
            let question = lib.load_question(item.question_id)?;
            chosen.push((item.question_id, question.kind, item.reason));
        }
    }
    if chosen.is_empty() {
        return Err(AppError::msg(
            "The composer did not pick any approved candidate. Compose again, or switch to Mock mode.",
        ));
    }
    let mut notes = selection.coverage_notes;
    if ignored > 0 {
        notes.push(format!(
            "有 {ignored} 道入选题目不符合这次组卷要求，已跳过。"
        ));
    }
    chosen = enforce_stimulus_integrity(lib, chosen)?;
    let coverage = coverage_for(lib, &blueprint, &chosen, notes)?;
    let exam_id = lib.create_exam(
        &blueprint.title,
        subject_id,
        template,
        blueprint.time_limit_minutes,
        blueprint.request_text.as_deref(),
        Some(&blueprint),
    )?;
    lib.save_exam_selection(exam_id, &chosen, &coverage)?;
    lib.load_exam(exam_id)
}

fn retrieve_candidates(
    lib: &Library,
    secrets: &dyn SecretStore,
    blueprint: &ExamBlueprint,
) -> AppResult<Vec<CandidateCard>> {
    let subject_id = lib.subject_id_for_code(&blueprint.subject_code).ok();
    let query_text = blueprint
        .request_text
        .clone()
        .unwrap_or_else(|| blueprint.title.clone());
    let mut hits = search_bank(
        lib,
        secrets,
        &BankSearchQuery {
            query: query_text,
            subject_id,
            unit: None,
            kind: None,
            has_image: None,
            difficulty: None,
            mode: Some("hybrid".into()),
            sort: None,
            sort_dir: None,
        },
    )?;
    if hits.is_empty() {
        hits = search_bank(
            lib,
            secrets,
            &BankSearchQuery {
                query: String::new(),
                subject_id,
                unit: None,
                kind: None,
                has_image: None,
                difficulty: None,
                mode: Some("hybrid".into()),
                sort: None,
                sort_dir: None,
            },
        )?;
    }

    let mut cards = Vec::new();
    let mut seen = HashSet::new();
    for hit in hits {
        if !seen.insert(hit.question.id) {
            continue;
        }
        if !keep_question(lib, blueprint, &hit.question)? {
            continue;
        }
        cards.push(card_from(&hit.question));
        if let Some(group) = hit.question.stimulus_group_id {
            for sibling_id in lib.stimulus_siblings(group)? {
                if seen.insert(sibling_id) {
                    let sibling = lib.load_question(sibling_id)?;
                    if keep_question(lib, blueprint, &sibling)? {
                        cards.push(card_from(&sibling));
                    }
                }
            }
        }
    }
    if cards.is_empty() {
        return Err(AppError::msg(
            "题库里没有符合这份要求的已入库题目。先核对并入库，或放宽单元和难度。",
        ));
    }
    Ok(cards)
}

fn keep_question(lib: &Library, blueprint: &ExamBlueprint, question: &QuestionRecord) -> AppResult<bool> {
    if question.status != "approved" {
        return Ok(false);
    }
    if question.images.iter().any(|img| img.missing) {
        return Ok(false);
    }
    if blueprint.exclude_recent {
        if let Some(year) = question.source_year {
            if year >= blueprint.recent_year_cutoff {
                return Ok(false);
            }
        }
    }
    if !blueprint.units.is_empty() {
        if let Some(unit) = &question.unit {
            if !blueprint.units.iter().any(|u| u == unit) {
                // Keep unit mismatches as lower-ranked fallbacks only when the bank is thin.
                let approved = lib.approved_question_ids()?.len();
                if approved > 8 {
                    return Ok(false);
                }
            }
        }
    }
    Ok(true)
}

fn card_from(question: &QuestionRecord) -> CandidateCard {
    CandidateCard {
        question_id: question.id,
        kind: question.kind.clone(),
        unit: question.unit.clone(),
        difficulty: question.difficulty,
        source_year: question.source_year,
        has_figure: question.images.iter().any(|img| !img.missing),
        stimulus_group_id: question.stimulus_group_id,
        stem: question.stem_md.clone(),
    }
}

fn enforce_stimulus_integrity(
    lib: &Library,
    items: Vec<(i64, String, String)>,
) -> AppResult<Vec<(i64, String, String)>> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for (id, slot, reason) in items {
        let question = lib.load_question(id)?;
        if let Some(group) = question.stimulus_group_id {
            for sibling in lib.stimulus_siblings(group)? {
                if seen.insert(sibling) {
                    let q = lib.load_question(sibling)?;
                    let sibling_reason = if sibling == id {
                        reason.clone()
                    } else {
                        "Kept with its stimulus group.".into()
                    };
                    out.push((sibling, q.kind, sibling_reason));
                }
            }
        } else if seen.insert(id) {
            out.push((id, slot, reason));
        }
    }
    Ok(out)
}

fn coverage_for(
    lib: &Library,
    blueprint: &ExamBlueprint,
    items: &[(i64, String, String)],
    notes: Vec<String>,
) -> AppResult<CoverageReport> {
    let mut units = HashSet::new();
    let mut mcq = 0;
    let mut frq = 0;
    let mut figures = 0;
    let mut diffs = Vec::new();
    for (id, slot, _) in items {
        let q = lib.load_question(*id)?;
        if slot == "frq" {
            frq += 1;
        } else {
            mcq += 1;
        }
        if let Some(unit) = q.unit {
            units.insert(unit);
        }
        if q.images.iter().any(|img| !img.missing) {
            figures += 1;
        }
        if let Some(d) = q.difficulty {
            diffs.push(d);
        }
    }
    let mut unit_list: Vec<_> = units.into_iter().collect();
    unit_list.sort();
    let mut notes = notes;
    if mcq != blueprint.mcq_count || frq != blueprint.frq_count {
        notes.push(format!(
            "Selected {mcq} MCQ and {frq} FRQ for a blueprint of {} MCQ and {} FRQ, keeping stimulus groups intact.",
            blueprint.mcq_count, blueprint.frq_count
        ));
    }
    Ok(CoverageReport {
        units: unit_list,
        mcq_count: mcq,
        frq_count: frq,
        figure_count: figures,
        difficulty_min: diffs.iter().copied().min(),
        difficulty_max: diffs.iter().copied().max(),
        notes,
    })
}

pub fn replace_item(
    lib: &Library,
    secrets: &dyn SecretStore,
    exam_id: i64,
    question_id: i64,
    harder: bool,
) -> AppResult<ExamRecord> {
    let exam = lib.load_exam(exam_id)?;
    let current = exam
        .items
        .iter()
        .find(|item| item.question_id == question_id)
        .ok_or_else(|| AppError::msg("That question is not on this exam."))?;
    let used: HashSet<i64> = exam.items.iter().map(|i| i.question_id).collect();
    let similar = crate::search::similar_questions(lib, secrets, question_id, 12)?;
    let mut pick = None;
    for hit in similar {
        if used.contains(&hit.question.id) {
            continue;
        }
        if hit.question.kind != current.question.kind {
            continue;
        }
        if hit.question.images.iter().any(|img| img.missing) {
            continue;
        }
        if harder {
            let current_diff = current.question.difficulty.unwrap_or(3);
            if hit.question.difficulty.unwrap_or(0) > current_diff {
                pick = Some(hit.question.id);
                break;
            }
        } else {
            pick = Some(hit.question.id);
            break;
        }
    }
    let new_id = pick.ok_or_else(|| {
        AppError::msg(if harder {
            "No harder approved item is available for this slot."
        } else {
            "No similar approved item is available for this slot."
        })
    })?;
    let reason = if harder {
        "Replaced with a harder similar item."
    } else {
        "Replaced with a similar item."
    };
    lib.replace_exam_question(exam_id, question_id, new_id, reason)?;
    lib.load_exam(exam_id)
}

pub fn build_composer(lib: &Library, secrets: &dyn SecretStore) -> AppResult<Box<dyn ExamComposer>> {
    let mode = lib
        .get_setting("adapter_mode")?
        .unwrap_or_else(|| "mock".into());
    if mode == "mock" {
        return Ok(Box::new(MockComposer));
    }
    Ok(Box::new(LiveComposer {
        endpoint: lib
            .get_setting("llm_endpoint")?
            .unwrap_or_else(|| "https://api.openai.com".into()),
        model: lib
            .get_setting("llm_model")?
            .unwrap_or_else(|| "gpt-4o-mini".into()),
        api_key: secrets.get_secret(llm_account())?.unwrap_or_default(),
    }))
}

pub fn refresh_coverage(lib: &Library, exam_id: i64) -> AppResult<CoverageReport> {
    let exam = lib.load_exam(exam_id)?;
    let blueprint = exam.blueprint.clone().unwrap_or(ExamBlueprint {
        title: exam.title.clone(),
        subject_code: exam.subject_code.clone().unwrap_or_else(|| "CALC_BC".into()),
        units: Vec::new(),
        mcq_count: exam.items.iter().filter(|i| i.question.kind == "mcq").count() as i64,
        frq_count: exam.items.iter().filter(|i| i.question.kind == "frq").count() as i64,
        difficulty: None,
        time_limit_minutes: exam.time_limit_minutes,
        must_include_figures: false,
        exclude_recent: false,
        recent_year_cutoff: 2024,
        request_text: exam.request_text.clone(),
    });
    let items: Vec<_> = exam
        .items
        .iter()
        .map(|item| {
            (
                item.question_id,
                item.question.kind.clone(),
                item.reason.clone().unwrap_or_default(),
            )
        })
        .collect();
    let coverage = coverage_for(lib, &blueprint, &items, Vec::new())?;
    let tuples: Vec<_> = exam
        .items
        .iter()
        .map(|item| {
            (
                item.question_id,
                item.slot.clone().unwrap_or_else(|| item.question.kind.clone()),
                item.reason.clone().unwrap_or_default(),
            )
        })
        .collect();
    lib.save_exam_selection(exam_id, &tuples, &coverage)?;
    Ok(coverage)
}

#[allow(dead_code)]
fn _keep_hashmap() -> HashMap<i64, i64> {
    HashMap::new()
}
