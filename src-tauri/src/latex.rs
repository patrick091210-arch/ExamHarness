use crate::db::Library;
use crate::error::AppResult;
use crate::models::{ExamItemRecord, ExamRecord};
use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};

pub struct RenderedExam {
    pub work_dir: PathBuf,
    pub student_tex: PathBuf,
    pub teacher_tex: PathBuf,
}

pub fn render_exam(lib: &Library, exam: &ExamRecord) -> AppResult<RenderedExam> {
    let work_dir = lib.root.join("compiles").join(&exam.uuid);
    fs::create_dir_all(work_dir.join("figures"))?;
    copy_figures(lib, exam, &work_dir)?;
    let student = build_tex(exam, false)?;
    let teacher = build_tex(exam, true)?;
    let student_tex = work_dir.join("student.tex");
    let teacher_tex = work_dir.join("teacher.tex");
    fs::write(&student_tex, student)?;
    fs::write(&teacher_tex, teacher)?;
    Ok(RenderedExam {
        work_dir,
        student_tex,
        teacher_tex,
    })
}

fn copy_figures(lib: &Library, exam: &ExamRecord, work_dir: &Path) -> AppResult<()> {
    for item in &exam.items {
        for image in item.question.images.iter().chain(
            item.stimulus
                .as_ref()
                .map(|s| s.images.iter())
                .into_iter()
                .flatten(),
        ) {
            if image.missing {
                continue;
            }
            let src = lib.root.join(&image.rel_path);
            if src.exists() {
                let dest = work_dir.join("figures").join(figure_name(image.id, &image.rel_path));
                fs::copy(&src, dest)?;
            }
        }
    }
    Ok(())
}

pub fn figure_name(id: i64, rel_path: &str) -> String {
    let ext = Path::new(rel_path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png");
    format!("fig-{id}.{ext}")
}

fn build_tex(exam: &ExamRecord, teacher: bool) -> AppResult<String> {
    let subject = exam
        .subject_code
        .clone()
        .unwrap_or_else(|| "AP".into())
        .replace('_', " ");
    let time = exam
        .time_limit_minutes
        .map(|m| format!("{m} minutes"))
        .unwrap_or_else(|| "Time as announced".into());
    let mut body = String::new();
    body.push_str(&preamble(&exam.title, &subject, teacher));
    body.push_str("\\begin{center}\n");
    body.push_str("{\\Large\\textbf{AP Examination}}\\\\\n");
    body.push_str(&format!("{{\\large {}}}\\\\\n", escape_text(&exam.title)));
    body.push_str(&format!("{}\\\\\n", escape_text(&subject)));
    if teacher {
        body.push_str("{\\bfseries Teacher Edition --- Answers and Scoring}\\\\\n");
    } else {
        body.push_str("{\\bfseries Student Edition}\\\\\n");
    }
    body.push_str(&format!("Time: {}\\\\\n", escape_text(&time)));
    body.push_str("\\end{center}\n\\vspace{0.6em}\n");
    body.push_str("\\noindent\\textbf{Instructions.} ");
    body.push_str(&markdown_to_latex(
        exam.instructions_md
            .as_deref()
            .unwrap_or("Answer every question. Show work on free-response items."),
        exam,
    ));
    body.push_str("\n\\vspace{1em}\n");

    let mcq: Vec<_> = exam
        .items
        .iter()
        .filter(|item| item.question.kind == "mcq")
        .collect();
    let frq: Vec<_> = exam
        .items
        .iter()
        .filter(|item| item.question.kind == "frq")
        .collect();

    if !mcq.is_empty() {
        body.push_str("\\section*{Section I: Multiple Choice}\n");
        body.push_str("Choose the best answer for each question.\n\n");
        write_items(&mut body, exam, &mcq, teacher)?;
    }
    if !frq.is_empty() {
        body.push_str("\\section*{Section II: Free Response}\n");
        body.push_str("Show your work. Credit depends on the reasoning you write.\n\n");
        write_items(&mut body, exam, &frq, teacher)?;
    }
    if teacher {
        body.push_str("\\section*{Answer Key and Scoring Notes}\n");
        body.push_str("\\begin{enumerate}\n");
        for item in exam.items.iter() {
            body.push_str("\\item ");
            body.push_str(&format!(
                "\\textbf{{Question {}.}} ",
                item_number(exam, item)
            ));
            body.push_str(&markdown_to_latex(
                item.question.answer_key.as_deref().unwrap_or("No key recorded."),
                exam,
            ));
            if let Some(notes) = item
                .question
                .scoring_notes_md
                .as_deref()
                .or(item.question.explanation_md.as_deref())
            {
                body.push_str("\\\\\n\\textit{Scoring.} ");
                body.push_str(&markdown_to_latex(notes, exam));
            }
            body.push('\n');
        }
        body.push_str("\\end{enumerate}\n");
    }
    body.push_str("\\end{document}\n");
    Ok(body)
}

fn write_items(
    body: &mut String,
    exam: &ExamRecord,
    items: &[&ExamItemRecord],
    teacher: bool,
) -> AppResult<()> {
    let mut seen_stim = std::collections::HashSet::new();
    for (index, item) in items.iter().enumerate() {
        if let Some(stim) = &item.stimulus {
            if seen_stim.insert(stim.id) {
                body.push_str("\\noindent\\textbf{");
                body.push_str(&escape_text(stim.title.as_deref().unwrap_or("Stimulus")));
                body.push_str("}\\par\n");
                body.push_str(&markdown_to_latex(&stim.body_md, exam));
                body.push_str("\\par\n\\vspace{0.6em}\n");
            }
        }
        body.push_str("\\par\n");
        body.push_str(&format!(
            "\\noindent\\textbf{{{}.}} ",
            index + 1
        ));
        body.push_str(&format!("% QID:{}\n", item.question_id));
        body.push_str(&markdown_to_latex(&item.question.stem_md, exam));
        body.push_str("\\par\n");
        if item.question.kind == "mcq" {
            body.push_str("\\begin{enumerate}[label=(\\Alph*)]\n");
            for choice in &item.question.choices {
                body.push_str("\\item ");
                body.push_str(&markdown_to_latex(&choice.text_md, exam));
                body.push('\n');
            }
            body.push_str("\\end{enumerate}\n");
        } else {
            body.push_str("\\vspace{1.4em}\n\\noindent\\rule{\\textwidth}{0.2pt}\n\\vspace{1.4em}\n");
        }
        if teacher {
            body.push_str("\\textit{Key:} ");
            body.push_str(&markdown_to_latex(
                item.question.answer_key.as_deref().unwrap_or("—"),
                exam,
            ));
            body.push_str("\n\n");
        }
        body.push_str("\\vspace{0.8em}\n");
    }
    Ok(())
}

fn item_number(exam: &ExamRecord, item: &ExamItemRecord) -> usize {
    exam.items
        .iter()
        .filter(|other| other.question.kind == item.question.kind)
        .position(|other| other.question_id == item.question_id)
        .map(|i| i + 1)
        .unwrap_or(1)
}

fn preamble(_title: &str, subject: &str, teacher: bool) -> String {
    format!(
        "\\documentclass[11pt]{{article}}\n\
         \\usepackage[margin=1in]{{geometry}}\n\
         \\usepackage{{amsmath,amssymb,graphicx,enumitem,fancyhdr}}\n\
         \\pagestyle{{fancy}}\n\
         \\fancyhf{{}}\n\
         \\lhead{{{}}}\n\
         \\rhead{{{}}}\n\
         \\cfoot{{\\thepage}}\n\
         \\begin{{document}}\n",
        escape_text(subject),
        if teacher { "Teacher" } else { "Student" }
    )
}

pub fn markdown_to_latex(markdown: &str, exam: &ExamRecord) -> String {
    let image_re = Regex::new(r"!\[([^\]]*)\]\(([^)]+)\)").unwrap();
    let mut out = String::new();
    let mut last = 0;
    for caps in image_re.captures_iter(markdown) {
        let m = caps.get(0).unwrap();
        out.push_str(&convert_text(&markdown[last..m.start()]));
        let reference = caps.get(2).unwrap().as_str();
        if let Some(id) = reference
            .strip_prefix("apforge://image/")
            .and_then(|s| s.parse::<i64>().ok())
        {
            if let Some(image) = find_image(exam, id) {
                if !image.missing {
                    out.push_str("\\begin{samepage}\n\\begin{center}\n");
                    out.push_str(&format!(
                        "\\includegraphics[width=0.85\\textwidth,keepaspectratio]{{figures/{}}}\n",
                        figure_name(image.id, &image.rel_path)
                    ));
                    out.push_str("\\end{center}\n\\end{samepage}\n");
                }
            }
        }
        last = m.end();
    }
    out.push_str(&convert_text(&markdown[last..]));
    out
}

fn find_image<'a>(exam: &'a ExamRecord, id: i64) -> Option<&'a crate::models::ImageAsset> {
    for item in &exam.items {
        if let Some(image) = item.question.images.iter().find(|img| img.id == id) {
            return Some(image);
        }
        if let Some(stim) = &item.stimulus {
            if let Some(image) = stim.images.iter().find(|img| img.id == id) {
                return Some(image);
            }
        }
    }
    None
}

fn convert_text(text: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() && chars[i + 1] == '$' {
            out.push_str("\\$");
            i += 2;
            continue;
        }
        if chars[i] == '$' {
            let display = i + 1 < chars.len() && chars[i + 1] == '$';
            let delim = if display { "$$" } else { "$" };
            out.push_str(delim);
            i += delim.len();
            while i < chars.len() {
                if chars[i] == '$' {
                    if display && i + 1 < chars.len() && chars[i + 1] == '$' {
                        out.push_str("$$");
                        i += 2;
                        break;
                    } else if !display {
                        out.push('$');
                        i += 1;
                        break;
                    }
                }
                out.push(chars[i]);
                i += 1;
            }
            continue;
        }
        out.push_str(&escape_char(chars[i]));
        i += 1;
    }
    out.replace("\n\n", "\\par\n").replace('\n', " ")
}

fn escape_text(text: &str) -> String {
    text.chars().map(|c| escape_char(c)).collect()
}

fn escape_char(c: char) -> String {
    match c {
        '&' => "\\&".into(),
        '%' => "\\%".into(),
        '#' => "\\#".into(),
        '_' => "\\_".into(),
        '{' => "\\{".into(),
        '}' => "\\}".into(),
        '~' => "\\textasciitilde{}".into(),
        '^' => "\\textasciicircum{}".into(),
        '\\' => "\\textbackslash{}".into(),
        other => other.to_string(),
    }
}
