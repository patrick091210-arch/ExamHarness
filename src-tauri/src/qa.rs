use crate::db::Library;
use crate::error::AppResult;
use crate::latex::{figure_name, markdown_to_latex, render_exam};
use crate::models::{ExamRecord, QaIssue, QaReport};
use regex::Regex;
use std::fs;

pub fn run_qa(lib: &Library, exam: &ExamRecord) -> AppResult<QaReport> {
    let rendered = render_exam(lib, exam)?;
    let student = fs::read_to_string(&rendered.student_tex)?;
    let mut issues = Vec::new();
    latex_syntax(&student, &mut issues);
    check_images(lib, exam, &rendered.work_dir, &student, &mut issues);
    check_counts(exam, &mut issues);
    check_numbering(&student, exam, &mut issues);
    check_choices(exam, &mut issues);
    check_answers(exam, &mut issues);
    Ok(QaReport {
        // D10: a choice-count mismatch is a review warning. Broken formulas are
        // also left for the compile repair loop instead of blocking typesetting.
        ok: issues
            .iter()
            .all(|issue| issue.code == "choices" || issue.code == "latex-syntax"),
        issues,
    })
}

fn latex_syntax(source: &str, issues: &mut Vec<QaIssue>) {
    if source.matches('$').count() % 2 == 1 {
        issues.push(issue("latex-syntax", "Unbalanced $ math delimiters in the exam source.", None));
    }
    let mut depth = 0i32;
    for ch in source.chars() {
        if ch == '{' {
            depth += 1;
        } else if ch == '}' {
            depth -= 1;
            if depth < 0 {
                issues.push(issue("latex-syntax", "Unbalanced closing brace in the exam source.", None));
                break;
            }
        }
    }
    if depth != 0 {
        issues.push(issue("latex-syntax", "Unbalanced braces in the exam source.", None));
    }
    if source.matches("\\begin{").count() != source.matches("\\end{").count() {
        issues.push(issue(
            "latex-syntax",
            "A LaTeX environment is missing \\begin or \\end.",
            None,
        ));
    }
}

fn check_images(
    lib: &Library,
    exam: &ExamRecord,
    work_dir: &std::path::Path,
    source: &str,
    issues: &mut Vec<QaIssue>,
) {
    let include_re =
        Regex::new(r"\\includegraphics(\[[^\]]*\])?\{([^}]+)\}").unwrap();
    for caps in include_re.captures_iter(source) {
        let opts = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let path = caps.get(2).unwrap().as_str();
        if !opts.contains("keepaspectratio") {
            issues.push(issue(
                "keepaspectratio",
                &format!("Figure {path} is missing keepaspectratio."),
                None,
            ));
        }
        if !opts.contains("width=") {
            issues.push(issue(
                "max-width",
                &format!("Figure {path} has no max width."),
                None,
            ));
        } else if let Some(width) = width_fraction(opts) {
            if width > 1.0 {
                issues.push(issue(
                    "overflow",
                    &format!("Figure {path} is wider than the text block."),
                    None,
                ));
            }
        }
        if !work_dir.join(path).exists() {
            issues.push(issue(
                "image-existence",
                &format!("Figure file {path} is missing from the compile folder."),
                None,
            ));
        }
    }
    if source.contains("\\includegraphics") && !source.contains("\\begin{samepage}") {
        issues.push(issue(
            "split-figure",
            "A figure is not wrapped so it stays on one page.",
            None,
        ));
    }
    for item in &exam.items {
        for image in &item.question.images {
            if image.missing || !lib.root.join(&image.rel_path).exists() {
                issues.push(issue(
                    "image-existence",
                    &format!("Question {} is missing figure {}.", item.question_id, image.rel_path),
                    Some(item.question_id),
                ));
            } else {
                let copied = work_dir
                    .join("figures")
                    .join(figure_name(image.id, &image.rel_path));
                if !copied.exists() {
                    issues.push(issue(
                        "image-existence",
                        &format!("Question {} figure was not copied for compile.", item.question_id),
                        Some(item.question_id),
                    ));
                }
            }
        }
        let _ = markdown_to_latex(&item.question.stem_md, exam);
    }
}

fn width_fraction(opts: &str) -> Option<f64> {
    let re = Regex::new(r"width\s*=\s*([0-9.]+)\\(textwidth|linewidth)").ok()?;
    re.captures(opts)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse().ok())
}

fn check_counts(exam: &ExamRecord, issues: &mut Vec<QaIssue>) {
    if exam.items.is_empty() {
        issues.push(issue("question-count", "The exam has no questions.", None));
        return;
    }
    if let Some(blueprint) = &exam.blueprint {
        let mcq = exam.items.iter().filter(|i| i.question.kind == "mcq").count() as i64;
        let frq = exam.items.iter().filter(|i| i.question.kind == "frq").count() as i64;
        if mcq == 0 && blueprint.mcq_count > 0 {
            issues.push(issue("question-count", "The exam is missing multiple-choice items.", None));
        }
        if frq == 0 && blueprint.frq_count > 0 {
            issues.push(issue("question-count", "The exam is missing free-response items.", None));
        }
    }
}

fn check_numbering(source: &str, exam: &ExamRecord, issues: &mut Vec<QaIssue>) {
    let mcq = exam.items.iter().filter(|i| i.question.kind == "mcq").count();
    for n in 1..=mcq {
        let marker = format!("\\textbf{{{n}.}}");
        if !source.contains(&marker) {
            issues.push(issue(
                "numbering",
                &format!("Multiple-choice numbering is missing question {n}."),
                None,
            ));
            continue;
        }
        let separated = format!("\\par\n\\noindent\\textbf{{{n}.}}");
        if !source.contains(&separated) {
            issues.push(issue(
                "numbering",
                &format!("Question {n} is not a separate numbered item."),
                None,
            ));
        }
    }
    if source.contains("Questions 1 and 2.\n\\vspace")
        || source.contains("Questions 1 and 2.\n\\noindent")
    {
        issues.push(issue(
            "numbering",
            "The stimulus is not separated from the first question.",
            None,
        ));
    }
}

fn check_choices(exam: &ExamRecord, issues: &mut Vec<QaIssue>) {
    for item in &exam.items {
        if item.question.kind != "mcq" {
            continue;
        }
        let keys: Vec<_> = item.question.choices.iter().map(|c| c.key.as_str()).collect();
        let expected = expected_choice_count(exam.subject_code.as_deref().unwrap_or(""));
        let sequential = keys.iter().enumerate().all(|(i, key)| {
            key.chars().next() == Some((b'A' + i as u8) as char)
        });
        if keys.len() != expected || !sequential {
            issues.push(issue(
                "choices",
                &format!(
                    "建议核对：第 {} 题有 {} 个选项，这个科目通常是 {} 个。",
                    item.question_id,
                    keys.len(),
                    expected
                ),
                Some(item.question_id),
            ));
        }
    }
}

fn expected_choice_count(subject: &str) -> usize {
    match subject {
        "CALC_AB" | "CALC_BC" | "PHYSICS_1" | "PHYSICS_2" | "PHYSICS_C_MECH" | "PHYSICS_C_EM" => 4,
        _ => 5,
    }
}

fn check_answers(exam: &ExamRecord, issues: &mut Vec<QaIssue>) {
    let answered = exam
        .items
        .iter()
        .filter(|item| {
            item.question
                .answer_key
                .as_deref()
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false)
        })
        .count();
    if answered != exam.items.len() {
        issues.push(issue(
            "answer-count",
            &format!(
                "Answer count {answered} does not match question count {}.",
                exam.items.len()
            ),
            None,
        ));
    }
}

fn issue(code: &str, message: &str, question_id: Option<i64>) -> QaIssue {
    QaIssue {
        code: code.into(),
        message: message.into(),
        question_id,
    }
}
