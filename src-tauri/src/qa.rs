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
    // Scan with escape awareness so `\{`, `\}`, `\$`, `\\`, and `%` comments
    // are not miscounted as unmatched delimiters or braces. Also check `\(...\)`
    // and `\[...\]` math delimiter pairing.
    let mut dollars = 0usize;
    let mut depth = 0i32;
    let mut extra_close = false;
    let mut paren_math = 0i32;
    let mut bracket_math = 0i32;
    let mut math_mismatch = false;

    for line in source.lines() {
        let mut chars = line.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch == '%' {
                break;
            }
            if ch == '\\' {
                if let Some(next) = chars.next() {
                    match next {
                        '(' => paren_math += 1,
                        ')' => {
                            paren_math -= 1;
                            if paren_math < 0 {
                                math_mismatch = true;
                            }
                        }
                        '[' => bracket_math += 1,
                        ']' => {
                            bracket_math -= 1;
                            if bracket_math < 0 {
                                math_mismatch = true;
                            }
                        }
                        _ => {}
                    }
                }
                continue;
            }
            match ch {
                '$' => dollars += 1,
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth < 0 {
                        extra_close = true;
                        break;
                    }
                }
                _ => {}
            }
        }
        if extra_close {
            break;
        }
    }
    if dollars % 2 == 1 || math_mismatch || paren_math != 0 || bracket_math != 0 {
        issues.push(issue("latex-syntax", "试卷源码里的公式符号 $ 或 \\( \\) 没有成对出现。", None));
    }
    if extra_close {
        issues.push(issue("latex-syntax", "试卷源码里有多余的右花括号。", None));
    } else if depth != 0 {
        issues.push(issue("latex-syntax", "试卷源码里的花括号没有成对出现。", None));
    }
    if source.matches("\\begin{").count() != source.matches("\\end{").count() {
        issues.push(issue(
            "latex-syntax",
            "试卷源码里有未配对的 begin 或 end。",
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
                &format!("配图 {path} 没有保持比例。"),
                None,
            ));
        }
        if !opts.contains("width=") {
            issues.push(issue(
                "max-width",
                &format!("配图 {path} 没有限制宽度。"),
                None,
            ));
        } else if let Some(width) = width_fraction(opts) {
            if width > 1.0 {
                issues.push(issue(
                    "overflow",
                    &format!("配图 {path} 比正文区域更宽。"),
                    None,
                ));
            }
        }
        if !work_dir.join(path).exists() {
            issues.push(issue(
                "image-existence",
                &format!("排版文件夹里找不到配图 {path}。"),
                None,
            ));
        }
    }
    if source.contains("\\includegraphics") && !source.contains("\\begin{samepage}") {
        issues.push(issue(
            "split-figure",
            "有配图没有包在同一页里，可能会被拆开。",
            None,
        ));
    }
    for item in &exam.items {
        for image in &item.question.images {
            if image.missing || !lib.root.join(&image.rel_path).exists() {
                issues.push(issue(
                    "image-existence",
                    &format!("第 {} 题缺少配图 {}。", item.question_id, image.rel_path),
                    Some(item.question_id),
                ));
            } else {
                let copied = work_dir
                    .join("figures")
                    .join(figure_name(image.id, &image.rel_path));
                if !copied.exists() {
                    issues.push(issue(
                        "image-existence",
                        &format!("第 {} 题的配图没有复制到排版文件夹。", item.question_id),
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
        issues.push(issue("question-count", "这份试卷还没有题目。", None));
        return;
    }
    if let Some(blueprint) = &exam.blueprint {
        let mcq = exam.items.iter().filter(|i| i.question.kind == "mcq").count() as i64;
        let frq = exam.items.iter().filter(|i| i.question.kind == "frq").count() as i64;
        if mcq == 0 && blueprint.mcq_count > 0 {
            issues.push(issue("question-count", "这份试卷缺少选择题。", None));
        }
        if frq == 0 && blueprint.frq_count > 0 {
            issues.push(issue("question-count", "这份试卷缺少简答题。", None));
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
                &format!("选择题编号缺少第 {n} 题。"),
                None,
            ));
            continue;
        }
        let separated = format!("\\par\n\\noindent\\textbf{{{n}.}}");
        if !source.contains(&separated) {
            issues.push(issue(
                "numbering",
                &format!("第 {n} 题没有单独成题。"),
                None,
            ));
        }
    }
    if source.contains("Questions 1 and 2.\n\\vspace")
        || source.contains("Questions 1 and 2.\n\\noindent")
    {
        issues.push(issue(
            "numbering",
            "共享材料没有和第一题分开。",
            None,
        ));
    }
}

fn check_choices(exam: &ExamRecord, issues: &mut Vec<QaIssue>) {
    for (idx, item) in exam.items.iter().enumerate() {
        let display_no = idx + 1;
        if crate::db::is_missing_placeholder(&item.question.stem_md) {
            issues.push(issue(
                "missing-content",
                &format!(
                    "第 {display_no} 题的题干内容为空或存在识别缺失占位符，请先在题库中补全后再排版。"
                ),
                Some(item.question_id),
            ));
        }
        if item.question.kind != "mcq" {
            continue;
        }
        if item.question.choices.len() < 2 {
            issues.push(issue(
                "missing-choice",
                &format!("第 {display_no} 题缺少有效选项，请先在题库中补全后再排版。"),
                Some(item.question_id),
            ));
            continue;
        }
        for choice in &item.question.choices {
            if crate::db::is_missing_placeholder(&choice.text_md) {
                issues.push(issue(
                    "missing-choice",
                    &format!(
                        "第 {display_no} 题的选项 ({}) 内容为空或识别缺失，请先在题库中补全后再排版。",
                        choice.key
                    ),
                    Some(item.question_id),
                ));
            }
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
                    "建议核对：第 {display_no} 题有 {} 个选项，这个科目通常是 {} 个。",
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
                "已填写答案 {answered} 道，题目共 {} 道。",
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
