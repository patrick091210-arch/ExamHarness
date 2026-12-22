use crate::db::Library;
use crate::error::AppResult;
use crate::models::{Choice, ExamItemRecord, ExamRecord};
use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

static IMAGE_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"!\[([^\]]*)\]\(([^)]+)\)").unwrap());
static LEADING_NUM_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^\s*(?:(?:Question|Q\.?)\s*)?\d{1,3}\s*[.):]\s+").unwrap());
static HTML_TABLE_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?is)<table\b[^>]*>.*?</table>").unwrap());
static HTML_TR_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?is)<tr\b[^>]*>(.*?)</tr>").unwrap());
static HTML_CELL_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?is)<(th|td)\b([^>]*)>(.*?)</(?:th|td)>").unwrap());
static COLSPAN_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"(?i)colspan\s*=\s*["']?(\d+)["']?"#).unwrap());
static HTML_TAG_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?is)<[^>]+>").unwrap());
static SIGNED_NUM_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^-\d+(?:\.\d+)?$").unwrap());
static LATEX_ENV_BEGIN_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"\\begin\{(tabular|tabularx|array|align\*?|aligned|equation\*?|gather\*?|cases|matrix|pmatrix|bmatrix|vmatrix|center)\}",
    )
    .unwrap()
});
static PIPE_SEP_CELL_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^:?(?:-{2,}|—+|–+):?$").unwrap());
static INLINE_COLLAPSED_SEP_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\|\s*:?(?:-{2,}|—+|–+):?\s*(?:\|\s*:?(?:-{2,}|—+|–+):?\s*)+\|").unwrap());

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
                let dest = work_dir
                    .join("figures")
                    .join(figure_name(image.id, &image.rel_path));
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

/// Strips duplicate source question numbers like `"88. The function..."` or
/// `"Q12) ..."` while preserving decimals (`"2.5 meters"`).
pub fn strip_leading_question_number(stem: &str) -> &str {
    if let Some(m) = LEADING_NUM_RE.find(stem) {
        let rest = &stem[m.end()..];
        if !rest.trim().is_empty() {
            return rest;
        }
    }
    stem
}

fn subject_display_name(code: Option<&str>) -> String {
    match code.unwrap_or("").trim() {
        "CALC_AB" => "AP Calculus AB".into(),
        "CALC_BC" => "AP Calculus BC".into(),
        "PHYSICS_C_MECH" => "AP Physics C: Mechanics".into(),
        "PHYSICS_C_EM" => "AP Physics C: Electricity and Magnetism".into(),
        "PHYSICS_1" => "AP Physics 1".into(),
        "PHYSICS_2" => "AP Physics 2".into(),
        "CHEM" => "AP Chemistry".into(),
        "BIO" => "AP Biology".into(),
        "US_HISTORY" => "AP United States History".into(),
        "ENG_LANG" => "AP English Language".into(),
        "STATS" => "AP Statistics".into(),
        "" => "AP Examination".into(),
        other => other.replace('_', " "),
    }
}

fn build_tex(exam: &ExamRecord, teacher: bool) -> AppResult<String> {
    let subject = subject_display_name(exam.subject_code.as_deref());
    let time = exam
        .time_limit_minutes
        .map(|m| format!("{m} minutes"))
        .unwrap_or_else(|| "Time as announced".into());
    let total_questions = exam.items.len();

    let mut body = String::new();
    body.push_str(&preamble(&exam.title, &subject, teacher));
    body.push_str("\\thispagestyle{firstpage}\n");

    // --- Publication-grade AP Exam Title Header ---
    body.push_str("\\noindent{\\color{apAccent}\\rule{\\textwidth}{1.5pt}}\\\\[0.55em]\n");
    body.push_str("{\\centering\n");
    if teacher {
        body.push_str(
            "{\\small\\sffamily\\bfseries\\color{apAccent} AP EXAMINATION \\quad$\\cdot$\\quad TEACHER EDITION --- ANSWER KEY}\\\\[0.35em]\n",
        );
    } else {
        body.push_str(
            "{\\small\\sffamily\\bfseries\\color{apAccent} AP EXAMINATION \\quad$\\cdot$\\quad STUDENT EDITION}\\\\[0.35em]\n",
        );
    }
    body.push_str(&format!(
        "{{\\LARGE\\bfseries {}}}\\\\[0.35em]\n",
        escape_text(&exam.title)
    ));
    let mut meta_parts = Vec::new();
    if !exam
        .title
        .to_lowercase()
        .contains(&subject.to_lowercase())
    {
        meta_parts.push(escape_text(&subject));
    }
    meta_parts.push(format!("Time: {}", escape_text(&time)));
    meta_parts.push(format!(
        "{total_questions} {}",
        if total_questions == 1 {
            "Question"
        } else {
            "Questions"
        }
    ));
    body.push_str(&format!(
        "{{\\small\\sffamily\\color{{apMuted}} {}}}\\\\[0.45em]\n",
        meta_parts.join(" \\quad\\textbar\\quad ")
    ));
    body.push_str("\\par}\n");
    body.push_str("\\noindent{\\color{apRule}\\rule{\\textwidth}{0.6pt}}\\\\[0.6em]\n");

    if !teacher {
        body.push_str(
            "{\\small\\sffamily\\color{apMuted}\\noindent Name:}\\;\\hrulefill\\hspace{1.4em}\
             {\\small\\sffamily\\color{apMuted}Date:}\\;\\rule{2.7cm}{0.4pt}\\hspace{1.4em}\
             {\\small\\sffamily\\color{apMuted}Score:}\\;\\rule{1.6cm}{0.4pt}\\\\[0.75em]\n",
        );
    }

    // --- Instructions Callout Box ---
    let instructions_tex = markdown_to_latex(
        exam.instructions_md
            .as_deref()
            .unwrap_or("Answer every question. Show work on free-response items."),
        exam,
    );
    body.push_str(
        "\\noindent\\setlength{\\fboxsep}{7pt}\\fcolorbox{apRule}{apCalloutBg}{\\parbox{\\dimexpr\\textwidth-2\\fboxsep-2\\fboxrule}{\\small\\textbf{\\color{apAccent}Instructions.} ",
    );
    body.push_str(&instructions_tex);
    body.push_str("}}\n\\vspace{0.85em}\n\n");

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
        write_section_header(
            &mut body,
            "Section I: Multiple Choice",
            "Choose the best answer for each question.",
        );
        write_items(&mut body, exam, &mcq, teacher)?;
    }
    if !frq.is_empty() {
        if !mcq.is_empty() {
            body.push_str("\\vspace{0.6em}\n");
        }
        write_section_header(
            &mut body,
            "Section II: Free Response",
            "Show your work clearly. Credit depends on the mathematical reasoning you write.",
        );
        write_items(&mut body, exam, &frq, teacher)?;
    }

    if teacher {
        write_teacher_answer_section(&mut body, exam);
    }

    body.push_str("\\end{document}\n");
    Ok(body)
}

fn write_section_header(body: &mut String, heading: &str, subtitle: &str) {
    body.push_str("\\needspace{10\\baselineskip}\n");
    body.push_str(&format!(
        "\\noindent{{\\large\\bfseries\\sffamily\\color{{apAccent}} {}}}\\\\[0.15em]\n",
        escape_text(heading)
    ));
    body.push_str("\\noindent{\\color{apAccent}\\rule{\\textwidth}{0.7pt}}\\\\[0.25em]\n");
    body.push_str(&format!(
        "\\noindent{{\\small\\itshape\\color{{apMuted}} {}}}\n\\par\\nopagebreak[4]\\vspace{{0.55em}}\n\n",
        escape_text(subtitle)
    ));
}

fn write_teacher_answer_section(body: &mut String, exam: &ExamRecord) {
    body.push_str("\\newpage\n");
    write_section_header(
        body,
        "Answer Key and Scoring Notes",
        "Quick reference followed by item-by-item answers and scoring guidance.",
    );

    // Compact quick-reference grid for MCQs
    let mcq_keys: Vec<(usize, String)> = exam
        .items
        .iter()
        .filter(|item| item.question.kind == "mcq")
        .enumerate()
        .map(|(i, item)| {
            let key = item
                .question
                .answer_key
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("---")
                .to_string();
            (i + 1, key)
        })
        .collect();

    if !mcq_keys.is_empty() {
        let cols = mcq_keys.len().min(5);
        body.push_str("\\begin{center}\n\\begingroup\n\\renewcommand{\\arraystretch}{1.35}\n\\setlength{\\tabcolsep}{10pt}\n\\arrayrulecolor{apTableRule}\n");
        let spec = format!("|{}|", vec!["c"; cols].join("|"));
        body.push_str(&format!("\\begin{{tabular}}{{{spec}}}\n\\hline\n"));
        for chunk in mcq_keys.chunks(cols) {
            let mut cells: Vec<String> = chunk
                .iter()
                .map(|(n, k)| format!("\\textbf{{{n}.}}\\;{}", convert_inline_text(k, false)))
                .collect();
            while cells.len() < cols {
                cells.push(String::new());
            }
            body.push_str(&format!("{} \\\\\n\\hline\n", cells.join(" & ")));
        }
        body.push_str("\\end{tabular}\n\\endgroup\n\\end{center}\n\\vspace{0.6em}\n");
    }

    body.push_str("\\begin{itemize}[label={},leftmargin=0pt,itemsep=8pt,parsep=2pt]\n");
    for item in exam.items.iter() {
        let section_prefix = if item.question.kind == "frq" {
            "FRQ "
        } else {
            "Question "
        };
        body.push_str("\\item ");
        body.push_str(&format!(
            "\\textbf{{{section_prefix}{}.}}\\quad\\textbf{{",
            item_number(exam, item)
        ));
        body.push_str(&markdown_to_latex(
            item.question
                .answer_key
                .as_deref()
                .unwrap_or("No key recorded."),
            exam,
        ));
        body.push('}');
        if let Some(notes) = item
            .question
            .scoring_notes_md
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                item.question
                    .explanation_md
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
            })
        {
            body.push_str("\\\\[0.25em]\n{\\small\\textbf{\\color{apAccent}Scoring:}\\; {\\color{apMuted}");
            body.push_str(&markdown_to_latex(notes, exam));
            body.push_str("}}");
        }
        body.push('\n');
    }
    body.push_str("\\end{itemize}\n");
}

fn write_items(
    body: &mut String,
    exam: &ExamRecord,
    items: &[&ExamItemRecord],
    teacher: bool,
) -> AppResult<()> {
    // Map each stimulus id to the list of 1-based item numbers in this section that reference it.
    let mut stim_ranges: HashMap<i64, Vec<usize>> = HashMap::new();
    for (idx, item) in items.iter().enumerate() {
        if let Some(stim) = &item.stimulus {
            stim_ranges.entry(stim.id).or_default().push(idx + 1);
        }
    }

    let mut seen_stim = HashSet::new();
    for (index, item) in items.iter().enumerate() {
        if let Some(stim) = &item.stimulus {
            if seen_stim.insert(stim.id) {
                let nums = stim_ranges.get(&stim.id).cloned().unwrap_or_default();
                let has_image = IMAGE_RE.is_match(&stim.body_md);
                // Keep compact stimuli (e.g., tables) glued to their first question.
                if !has_image {
                    body.push_str("\\needspace{11\\baselineskip}\n");
                } else {
                    body.push_str("\\needspace{10\\baselineskip}\n");
                }

                let custom_title = stim
                    .title
                    .as_deref()
                    .map(str::trim)
                    .filter(|t| !t.is_empty() && !t.eq_ignore_ascii_case("stimulus"));

                if nums.len() > 1 {
                    let first = nums.first().copied().unwrap_or(index + 1);
                    let last = nums.last().copied().unwrap_or(first);
                    body.push_str(&format!(
                        "\\noindent{{\\small\\bfseries\\itshape\\color{{apAccent}} Questions {first}--{last} refer to the following information.}}\\par\n"
                    ));
                }
                if let Some(title) = custom_title {
                    body.push_str("\\noindent\\textbf{");
                    body.push_str(&convert_inline_text(title, false));
                    body.push_str("}\\par\n");
                }
                body.push_str("\\noindent ");
                body.push_str(&markdown_to_latex(&stim.body_md, exam));
                body.push_str("\\par\n\\nopagebreak[4]\\vspace{0.45em}\n");
            }
        }

        let cleaned_stem = strip_leading_question_number(&item.question.stem_md);
        let is_short_math_stem = {
            let t = cleaned_stem.trim();
            t.len() <= 80
                && !t.contains('\n')
                && !IMAGE_RE.is_match(t)
                && ((t.starts_with('$') && t.ends_with('$'))
                    || (t.starts_with("\\(") && t.ends_with("\\)")))
        };
        let stem_tex = if is_short_math_stem {
            convert_inline_text(cleaned_stem.trim(), true)
        } else {
            markdown_to_latex(cleaned_stem, exam)
        };
        let atomic_mcq = item.question.kind == "mcq"
            && cleaned_stem.len() < 1200
            && !IMAGE_RE.is_match(cleaned_stem);

        if atomic_mcq {
            body.push_str("\\noindent\\begin{minipage}{\\linewidth}\n");
        } else {
            body.push_str("\\needspace{12\\baselineskip}\n");
        }

        body.push_str("\\par\n");
        body.push_str(&format!("\\noindent\\textbf{{{}.}} ", index + 1));
        body.push_str(&format!("% QID:{}\n", item.question_id));
        body.push_str(&stem_tex);
        body.push_str("\\par\n");

        if item.question.kind == "mcq" {
            write_mcq_choices(body, exam, &item.question.choices);
        } else if teacher {
            body.push_str("\\vspace{0.5em}\n");
        } else {
            body.push_str(
                "\\vspace{0.6em}\n\\noindent\\fcolorbox{apRule}{white}{\\parbox{\\dimexpr\\textwidth-2\\fboxsep-2\\fboxrule}{\\vspace{1.8in}}}\n\\vspace{0.6em}\n",
            );
        }

        if teacher {
            let key_tex = markdown_to_latex(
                item.question.answer_key.as_deref().unwrap_or("---"),
                exam,
            );
            body.push_str(
                "\\vspace{0.25em}\\noindent\\setlength{\\fboxsep}{4pt}\\fcolorbox{apRule}{apCalloutBg}{\\small\\textbf{\\color{apAccent}Key:}\\; ",
            );
            body.push_str(&key_tex);
            body.push_str("}\\par\n");
        }

        if atomic_mcq {
            body.push_str("\\end{minipage}\\par\n");
        }
        body.push_str("\\vspace{0.85em}\n");
    }
    Ok(())
}

fn write_mcq_choices(body: &mut String, exam: &ExamRecord, choices: &[Choice]) {
    if choices.is_empty() {
        return;
    }
    if should_use_horizontal_choices(choices) {
        let cols = choices.len();
        let spec = vec!["@{}l@{\\extracolsep{\\fill}}"; cols].join("");
        body.push_str("\\vspace{0.35em}\n\\noindent\\begin{tabular*}{\\linewidth}{");
        body.push_str(&spec);
        body.push_str("@{}}\n");
        let rendered: Vec<String> = choices
            .iter()
            .enumerate()
            .map(|(i, choice)| {
                let letter = choice
                    .key
                    .chars()
                    .next()
                    .unwrap_or((b'A' + i as u8) as char);
                let text = render_choice_text(&choice.text_md, exam);
                format!("\\textbf{{({letter})}}\\; {text}")
            })
            .collect();
        body.push_str(&rendered.join(" & "));
        body.push_str("\n\\end{tabular*}\n\\par\n");
        return;
    }

    body.push_str(
        "\\begin{enumerate}[label=\\textbf{(\\Alph*)},leftmargin=2.4em,itemsep=5.5pt,topsep=5pt,parsep=0pt]\n",
    );
    for choice in choices {
        body.push_str("\\item ");
        body.push_str(&render_choice_text(&choice.text_md, exam));
        body.push('\n');
    }
    body.push_str("\\end{enumerate}\n");
}

fn should_use_horizontal_choices(choices: &[Choice]) -> bool {
    if choices.is_empty() || choices.len() > 5 {
        return false;
    }
    let mut total_visible = 0usize;
    for c in choices {
        let trimmed = c.text_md.trim();
        if trimmed.contains('\n')
            || trimmed.contains("\\begin{")
            || trimmed.contains("![")
            || trimmed.contains('|')
            || trimmed.contains("$$")
            || trimmed.contains("\\[")
        {
            return false;
        }
        let approx = approx_visible_len(trimmed);
        if approx > 14 {
            return false;
        }
        total_visible += approx;
    }
    total_visible <= 44
}

fn approx_visible_len(s: &str) -> usize {
    // Strip LaTeX wrappers like `$`, `\(`, `\)`, `\frac`, `{`, `}` to estimate visual width.
    let stripped = s
        .replace("\\(", "")
        .replace("\\)", "")
        .replace('$', "")
        .replace("\\dfrac", "")
        .replace("\\frac", "")
        .replace("\\displaystyle", "")
        .replace(['{', '}'], "");
    stripped.chars().count()
}

fn render_choice_text(text: &str, exam: &ExamRecord) -> String {
    if IMAGE_RE.is_match(text)
        || HTML_TABLE_RE.is_match(text)
        || LATEX_ENV_BEGIN_RE.is_match(text)
    {
        return markdown_to_latex(text, exam);
    }
    convert_inline_text(text.trim(), true)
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
    let right_hdr = if teacher {
        "Teacher Edition"
    } else {
        "Student Edition"
    };
    format!(
        "\\documentclass[11pt]{{article}}\n\
         \\usepackage[top=0.85in,bottom=0.85in,left=0.85in,right=0.85in,headheight=15pt,headsep=16pt,footskip=24pt]{{geometry}}\n\
         \\usepackage{{lmodern}}\n\
         \\usepackage{{amsmath,amssymb,graphicx,enumitem,fancyhdr,array,booktabs,xcolor,colortbl,needspace,lastpage}}\n\
         \\definecolor{{apInk}}{{HTML}}{{111827}}\n\
         \\definecolor{{apAccent}}{{HTML}}{{1E3A5F}}\n\
         \\definecolor{{apMuted}}{{HTML}}{{475569}}\n\
         \\definecolor{{apRule}}{{HTML}}{{CBD5E1}}\n\
         \\definecolor{{apTableRule}}{{HTML}}{{64748B}}\n\
         \\definecolor{{apTableHeader}}{{HTML}}{{F1F5F9}}\n\
         \\definecolor{{apCalloutBg}}{{HTML}}{{F8FAFC}}\n\
         \\linespread{{1.15}}\n\
         \\setlength{{\\parindent}}{{0pt}}\n\
         \\setlength{{\\parskip}}{{4pt}}\n\
         \\pagestyle{{fancy}}\n\
         \\fancyhf{{}}\n\
         \\lhead{{\\small\\sffamily\\color{{apMuted}}{}}}\n\
         \\rhead{{\\small\\sffamily\\color{{apMuted}}{}}}\n\
         \\cfoot{{\\small\\sffamily\\color{{apMuted}}Page \\thepage\\ of \\pageref{{LastPage}}}}\n\
         \\renewcommand{{\\headrulewidth}}{{0.4pt}}\n\
         \\renewcommand{{\\headrule}}{{\\hbox to\\headwidth{{\\color{{apRule}}\\leaders\\hrule height \\headrulewidth\\hfill}}}}\n\
         \\fancypagestyle{{firstpage}}{{\n\
           \\fancyhf{{}}\n\
           \\renewcommand{{\\headrulewidth}}{{0pt}}\n\
           \\cfoot{{\\small\\sffamily\\color{{apMuted}}Page \\thepage\\ of \\pageref{{LastPage}}}}\n\
         }}\n\
         \\begin{{document}}\n\
         \\color{{apInk}}\n",
        escape_text(subject),
        right_hdr
    )
}

pub fn markdown_to_latex(markdown: &str, exam: &ExamRecord) -> String {
    if markdown.is_empty() {
        return String::new();
    }
    let normalized = markdown.replace("\r\n", "\n");
    let mut out = String::new();
    let mut last = 0;
    for caps in IMAGE_RE.captures_iter(&normalized) {
        let m = caps.get(0).unwrap();
        out.push_str(&convert_blocks(&normalized[last..m.start()]));
        let reference = caps.get(2).unwrap().as_str();
        if let Some(id) = reference
            .strip_prefix("apforge://image/")
            .and_then(|s| s.parse::<i64>().ok())
        {
            if let Some(image) = find_image(exam, id) {
                if !image.missing {
                    out.push_str("\\begin{samepage}\n\\begin{center}\n");
                    out.push_str(&format!(
                        "\\includegraphics[width=0.62\\textwidth,height=0.31\\textheight,keepaspectratio]{{figures/{}}}\n",
                        figure_name(image.id, &image.rel_path)
                    ));
                    out.push_str("\\end{center}\n\\end{samepage}\n");
                }
            }
        }
        last = m.end();
    }
    out.push_str(&convert_blocks(&normalized[last..]));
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

/// Converts a Markdown fragment (no image refs remaining) handling:
/// 1. Raw LaTeX environments (`\begin{tabular}...\end{tabular}`, `align*`, etc.)
/// 2. HTML `<table>...</table>` (common in MinerU v4 outputs)
/// 3. Multi-line and collapsed single-line Markdown pipe tables
/// 4. Prose paragraphs with full `$...$`, `$$...$$`, `\(...\)`, `\[...\]` math
/// Finds the next balanced `\begin{env}...\end{env}` block for supported environments.
fn find_next_latex_env(text: &str) -> Option<(usize, usize)> {
    let caps = LATEX_ENV_BEGIN_RE.captures(text)?;
    let full = caps.get(0)?;
    let env = caps.get(1)?.as_str();
    let end_tag = format!("\\end{{{env}}}");
    let after = &text[full.end()..];
    let rel_end = after.find(&end_tag)?;
    Some((full.start(), full.end() + rel_end + end_tag.len()))
}

fn convert_blocks(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    // Step 1: Extract raw LaTeX environments untouched
    let mut out = String::new();
    let mut rest = text;
    while let Some((start, end)) = find_next_latex_env(rest) {
        out.push_str(&convert_html_and_md_tables(&rest[..start]));
        out.push_str(&sanitize_math(&rest[start..end]));
        rest = &rest[end..];
    }
    out.push_str(&convert_html_and_md_tables(rest));
    out
}

fn convert_html_and_md_tables(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    if HTML_TABLE_RE.is_match(text) {
        let mut out = String::new();
        let mut last = 0;
        for m in HTML_TABLE_RE.find_iter(text) {
            out.push_str(&convert_markdown_tables_and_prose(&text[last..m.start()]));
            if let Some(table_tex) = html_table_to_latex(m.as_str()) {
                out.push_str(&table_tex);
            } else {
                out.push_str(&convert_prose_paragraphs(m.as_str()));
            }
            last = m.end();
        }
        out.push_str(&convert_markdown_tables_and_prose(&text[last..]));
        return out;
    }
    convert_markdown_tables_and_prose(text)
}

#[derive(Debug, Clone)]
struct TableCell {
    content: String,
    colspan: usize,
}

#[derive(Debug, Clone)]
struct ParsedTable {
    alignments: Vec<char>,
    rows: Vec<Vec<TableCell>>,
    has_header: bool,
}

fn html_table_to_latex(html: &str) -> Option<String> {
    let mut rows: Vec<Vec<TableCell>> = Vec::new();
    let mut has_th = false;
    for tr in HTML_TR_RE.captures_iter(html) {
        let inner = tr.get(1)?.as_str();
        let mut row = Vec::new();
        for cell_cap in HTML_CELL_RE.captures_iter(inner) {
            let tag = cell_cap.get(1).map(|m| m.as_str()).unwrap_or("td");
            if tag.eq_ignore_ascii_case("th") {
                has_th = true;
            }
            let attrs = cell_cap.get(2).map(|m| m.as_str()).unwrap_or("");
            let colspan = COLSPAN_RE
                .captures(attrs)
                .and_then(|c| c.get(1))
                .and_then(|m| m.as_str().parse::<usize>().ok())
                .unwrap_or(1)
                .max(1);
            let raw = cell_cap.get(3).map(|m| m.as_str()).unwrap_or("");
            let cleaned = decode_html_entities(&HTML_TAG_RE.replace_all(raw, " "))
                .trim()
                .to_string();
            row.push(TableCell {
                content: cleaned,
                colspan,
            });
        }
        if !row.is_empty() && row.iter().any(|c| !c.content.trim().is_empty()) {
            rows.push(row);
        }
    }
    if rows.is_empty() {
        return None;
    }
    let col_count = rows
        .iter()
        .map(|r| r.iter().map(|c| c.colspan).sum::<usize>())
        .max()
        .unwrap_or(0);
    if col_count == 0 {
        return None;
    }
    let table = ParsedTable {
        alignments: vec!['c'; col_count],
        has_header: has_th || rows.len() >= 2,
        rows,
    };
    Some(render_table(&table))
}

fn decode_html_entities(s: &str) -> String {
    s.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&minus;", "-")
}

fn convert_markdown_tables_and_prose(text: &str) -> String {
    if !text.contains('|') {
        return convert_prose_paragraphs(text);
    }
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out = String::new();
    let mut prose_buf: Vec<&str> = Vec::new();
    let mut i = 0;

    let flush_prose = |buf: &mut Vec<&str>, out: &mut String| {
        if !buf.is_empty() {
            let joined = buf.join("\n");
            out.push_str(&convert_prose_paragraphs(&joined));
            buf.clear();
        }
    };

    while i < lines.len() {
        let line = lines[i];

        // Case 1: Collapsed single-line Markdown table: `| x | 1 | 2 | |---|---|---| | f(x) | -2 | 1 |`
        if let Some((before, table, after)) = try_parse_collapsed_pipe_table(line) {
            flush_prose(&mut prose_buf, &mut out);
            if !before.trim().is_empty() {
                out.push_str(&convert_prose_paragraphs(before.trim()));
                out.push_str("\\par\n");
            }
            out.push_str(&render_table(&table));
            if !after.trim().is_empty() {
                out.push_str(&convert_prose_paragraphs(after.trim()));
            }
            i += 1;
            continue;
        }

        // Case 2: Standard multi-line Markdown pipe table (`| a | b |\n|---|---|\n| 1 | 2 |`)
        if i + 1 < lines.len()
            && is_pipe_row(line)
            && parse_separator_row(lines[i + 1]).is_some()
        {
            flush_prose(&mut prose_buf, &mut out);
            let alignments = parse_separator_row(lines[i + 1]).unwrap();
            let mut rows = vec![parse_pipe_cells(line)];
            i += 2;
            while i < lines.len() && is_pipe_row(lines[i]) && !lines[i].trim().is_empty() {
                rows.push(parse_pipe_cells(lines[i]));
                i += 1;
            }
            let table = normalize_pipe_table(rows, alignments, true);
            out.push_str(&render_table(&table));
            continue;
        }

        // Case 3: Headerless multi-line pipe table (2+ consecutive `|...|` rows with same >=2 columns)
        if is_strict_pipe_row(line) {
            let first_cells = parse_pipe_cells(line);
            if first_cells.len() >= 2 && i + 1 < lines.len() && is_strict_pipe_row(lines[i + 1]) {
                let mut rows = vec![first_cells.clone()];
                let mut j = i + 1;
                while j < lines.len() && is_strict_pipe_row(lines[j]) {
                    let c = parse_pipe_cells(lines[j]);
                    if c.len() == first_cells.len() {
                        rows.push(c);
                        j += 1;
                    } else {
                        break;
                    }
                }
                if rows.len() >= 2 {
                    flush_prose(&mut prose_buf, &mut out);
                    let aligns = vec!['c'; first_cells.len()];
                    let table = normalize_pipe_table(rows, aligns, true);
                    out.push_str(&render_table(&table));
                    i = j;
                    continue;
                }
            }
        }

        prose_buf.push(line);
        i += 1;
    }

    flush_prose(&mut prose_buf, &mut out);
    out
}

fn try_parse_collapsed_pipe_table(line: &str) -> Option<(String, ParsedTable, String)> {
    let sep_match = INLINE_COLLAPSED_SEP_RE.find(line)?;
    // Find start of table: earliest `|` before separator that starts the header row
    let prefix = &line[..sep_match.start()];
    let table_start = prefix.find('|')?;
    let before = line[..table_start].to_string();
    let tail = &line[table_start..];
    let table_end = tail.rfind('|')? + 1;
    let table_slice = &tail[..table_end];
    let after = tail[table_end..].to_string();

    // Split collapsed rows on `| |` (closing pipe, whitespace, opening pipe)
    let row_split = Regex::new(r"\|\s+\|").unwrap();
    let raw_rows: Vec<String> = row_split
        .split(table_slice)
        .map(|chunk| {
            let t = chunk.trim();
            let with_left = if t.starts_with('|') {
                t.to_string()
            } else {
                format!("|{t}")
            };
            if with_left.ends_with('|') {
                with_left
            } else {
                format!("{with_left}|")
            }
        })
        .collect();

    if raw_rows.len() < 3 {
        return None;
    }
    let sep_idx = raw_rows
        .iter()
        .position(|r| parse_separator_row(r).is_some())?;
    let alignments = parse_separator_row(&raw_rows[sep_idx])?;
    let mut data_rows = Vec::new();
    for (idx, r) in raw_rows.iter().enumerate() {
        if idx == sep_idx {
            continue;
        }
        let cells = parse_pipe_cells(r);
        if !cells.is_empty() {
            data_rows.push(cells);
        }
    }
    if data_rows.is_empty() {
        return None;
    }
    let table = normalize_pipe_table(data_rows, alignments, sep_idx > 0);
    Some((before, table, after))
}

fn is_pipe_row(line: &str) -> bool {
    let trimmed = line.trim();
    if !trimmed.contains('|') {
        return false;
    }
    // Avoid matching inline absolute values like `|x - 3|` in normal sentences.
    // A table row either starts & ends with `|` or has at least 2 unescaped pipes outside math.
    if trimmed.starts_with('|') && trimmed.ends_with('|') && count_pipes_outside_math(trimmed) >= 2
    {
        return true;
    }
    count_pipes_outside_math(trimmed) >= 2 && parse_pipe_cells(trimmed).len() >= 2
}

fn is_strict_pipe_row(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.starts_with('|') && trimmed.ends_with('|') && count_pipes_outside_math(trimmed) >= 3
}

fn count_pipes_outside_math(s: &str) -> usize {
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut count = 0;
    let mut in_dollar = false;
    let mut in_paren_math = false;
    let mut in_bracket_math = false;
    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() {
            match chars[i + 1] {
                '(' if !in_dollar && !in_bracket_math => {
                    in_paren_math = true;
                    i += 2;
                    continue;
                }
                ')' if in_paren_math => {
                    in_paren_math = false;
                    i += 2;
                    continue;
                }
                '[' if !in_dollar && !in_paren_math => {
                    in_bracket_math = true;
                    i += 2;
                    continue;
                }
                ']' if in_bracket_math => {
                    in_bracket_math = false;
                    i += 2;
                    continue;
                }
                _ => {
                    i += 2;
                    continue;
                }
            }
        }
        if chars[i] == '$' && !in_paren_math && !in_bracket_math {
            in_dollar = !in_dollar;
            i += 1;
            continue;
        }
        if chars[i] == '|' && !in_dollar && !in_paren_math && !in_bracket_math {
            count += 1;
        }
        i += 1;
    }
    count
}

fn split_cells_outside_math(line: &str) -> Vec<String> {
    let trimmed = line.trim();
    let trimmed = trimmed.strip_prefix('|').unwrap_or(trimmed);
    let trimmed = trimmed.strip_suffix('|').unwrap_or(trimmed);
    let chars: Vec<char> = trimmed.chars().collect();
    let mut cells = Vec::new();
    let mut cur = String::new();
    let mut i = 0;
    let mut in_dollar = false;
    let mut in_paren_math = false;
    let mut in_bracket_math = false;

    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() {
            match chars[i + 1] {
                '(' if !in_dollar && !in_bracket_math => in_paren_math = true,
                ')' if in_paren_math => in_paren_math = false,
                '[' if !in_dollar && !in_paren_math => in_bracket_math = true,
                ']' if in_bracket_math => in_bracket_math = false,
                '|' if !in_dollar && !in_paren_math && !in_bracket_math => {
                    cur.push('|');
                    i += 2;
                    continue;
                }
                _ => {}
            }
            cur.push(chars[i]);
            cur.push(chars[i + 1]);
            i += 2;
            continue;
        }
        if chars[i] == '$' && !in_paren_math && !in_bracket_math {
            in_dollar = !in_dollar;
            cur.push(chars[i]);
            i += 1;
            continue;
        }
        if chars[i] == '|' && !in_dollar && !in_paren_math && !in_bracket_math {
            cells.push(cur.trim().to_string());
            cur.clear();
            i += 1;
            continue;
        }
        cur.push(chars[i]);
        i += 1;
    }
    cells.push(cur.trim().to_string());
    cells
}

fn parse_pipe_cells(line: &str) -> Vec<TableCell> {
    split_cells_outside_math(line)
        .into_iter()
        .map(|content| TableCell {
            content,
            colspan: 1,
        })
        .collect()
}

fn parse_separator_row(line: &str) -> Option<Vec<char>> {
    let trimmed = line.trim();
    if !trimmed.contains('|') {
        return None;
    }
    let cells = split_cells_outside_math(trimmed);
    if cells.is_empty() {
        return None;
    }
    let mut aligns = Vec::with_capacity(cells.len());
    for cell in cells {
        let c = cell.trim();
        if !PIPE_SEP_CELL_RE.is_match(c) {
            return None;
        }
        let left = c.starts_with(':');
        let right = c.ends_with(':');
        let align = match (left, right) {
            (true, true) => 'c',
            (false, true) => 'r',
            (true, false) => 'l',
            // Default to centered columns for clean AP math/data tables.
            (false, false) => 'c',
        };
        aligns.push(align);
    }
    Some(aligns)
}

fn normalize_pipe_table(
    mut rows: Vec<Vec<TableCell>>,
    mut alignments: Vec<char>,
    has_header: bool,
) -> ParsedTable {
    rows.retain(|row| row.iter().any(|c| !c.content.trim().is_empty()));
    let cols = rows
        .iter()
        .map(|r| r.iter().map(|c| c.colspan).sum::<usize>())
        .max()
        .unwrap_or(alignments.len())
        .max(1);
    while alignments.len() < cols {
        alignments.push('c');
    }
    alignments.truncate(cols);
    for row in &mut rows {
        let mut span: usize = row.iter().map(|c| c.colspan).sum();
        while span < cols {
            row.push(TableCell {
                content: String::new(),
                colspan: 1,
            });
            span += 1;
        }
    }
    ParsedTable {
        alignments,
        rows,
        has_header,
    }
}

fn render_table(table: &ParsedTable) -> String {
    let cols = table.alignments.len();
    let max_row_chars = table
        .rows
        .iter()
        .map(|row| {
            row.iter()
                .map(|c| approx_visible_len(&c.content) + 3)
                .sum::<usize>()
        })
        .max()
        .unwrap_or(0);
    let needs_shrink = cols >= 8 || max_row_chars > 66;

    let col_spec = format!(
        "|{}|",
        table
            .alignments
            .iter()
            .map(|c| c.to_string())
            .collect::<Vec<_>>()
            .join("|")
    );

    let mut tex = String::new();
    tex.push_str("\n\\begin{samepage}\n\\begin{center}\n\\begingroup\n");
    tex.push_str("\\renewcommand{\\arraystretch}{1.42}\n");
    tex.push_str("\\setlength{\\tabcolsep}{10pt}\n");
    tex.push_str("\\arrayrulecolor{apTableRule}\n");
    if needs_shrink {
        tex.push_str("\\resizebox{\\linewidth}{!}{%\n");
    }
    tex.push_str(&format!("\\begin{{tabular}}{{{col_spec}}}\n\\hline\n"));
    for (row_idx, row) in table.rows.iter().enumerate() {
        if row_idx == 0 && table.has_header {
            tex.push_str("\\rowcolor{apTableHeader} ");
        }
        let cells: Vec<String> = row
            .iter()
            .map(|cell| {
                let rendered = render_table_cell(&cell.content);
                if cell.colspan > 1 {
                    format!("\\multicolumn{{{}}}{{|c|}}{{{rendered}}}", cell.colspan)
                } else {
                    rendered
                }
            })
            .collect();
        tex.push_str(&cells.join(" & "));
        tex.push_str(" \\\\\n\\hline\n");
    }
    tex.push_str("\\end{tabular}");
    if needs_shrink {
        tex.push_str("%\n}");
    }
    tex.push_str("\n\\endgroup\n\\end{center}\n\\end{samepage}\n");
    tex
}

fn render_table_cell(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if SIGNED_NUM_RE.is_match(trimmed) {
        return format!("${trimmed}$");
    }
    convert_inline_text(trimmed, false)
}

fn convert_prose_paragraphs(text: &str) -> String {
    convert_inline_text(text, false)
        .replace("\n\n", "\\par\n")
        .replace('\n', " ")
}

/// Converts inline prose, math (`$...$`, `$$...$$`, `\(...\)`, `\[...\]`),
/// inline code, and `**bold**` / `*italic*` to LaTeX.
fn convert_inline_text(text: &str, boost_choice_math: bool) -> String {
    let mut out = String::new();
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    let mut i = 0;

    while i < len {
        // Escaped currency `\$`
        if chars[i] == '\\' && i + 1 < len && chars[i + 1] == '$' {
            out.push_str("\\$");
            i += 2;
            continue;
        }

        // Inline LaTeX math `\(...\)`
        if chars[i] == '\\' && i + 1 < len && chars[i + 1] == '(' {
            i += 2;
            let mut inner = String::new();
            while i < len {
                if chars[i] == '\\' && i + 1 < len && chars[i + 1] == ')' {
                    i += 2;
                    break;
                }
                inner.push(chars[i]);
                i += 1;
            }
            let clean = maybe_boost_math(&sanitize_math(&inner), boost_choice_math);
            out.push_str("\\(");
            out.push_str(&clean);
            out.push_str("\\)");
            continue;
        }

        // Display LaTeX math `\[...\]`
        if chars[i] == '\\' && i + 1 < len && chars[i + 1] == '[' {
            i += 2;
            let mut inner = String::new();
            while i < len {
                if chars[i] == '\\' && i + 1 < len && chars[i + 1] == ']' {
                    i += 2;
                    break;
                }
                inner.push(chars[i]);
                i += 1;
            }
            let clean = sanitize_math(&inner);
            out.push_str("\\[");
            out.push_str(&clean);
            out.push_str("\\]");
            continue;
        }

        // Dollar math `$...$` or `$$...$$`
        if chars[i] == '$' {
            let display = i + 1 < len && chars[i + 1] == '$';
            let delim = if display { "$$" } else { "$" };
            i += delim.len();
            let mut inner = String::new();
            let mut closed = false;
            while i < len {
                if chars[i] == '\\' && i + 1 < len && chars[i + 1] == '$' {
                    inner.push_str("\\$");
                    i += 2;
                    continue;
                }
                if chars[i] == '$' {
                    if display && i + 1 < len && chars[i + 1] == '$' {
                        i += 2;
                        closed = true;
                        break;
                    } else if !display {
                        i += 1;
                        closed = true;
                        break;
                    }
                }
                inner.push(chars[i]);
                i += 1;
            }
            let clean = if display {
                sanitize_math(&inner)
            } else {
                maybe_boost_math(&sanitize_math(&inner), boost_choice_math)
            };
            out.push_str(delim);
            out.push_str(&clean);
            if closed {
                out.push_str(delim);
            }
            continue;
        }

        // Inline Markdown bold `**...**`
        if chars[i] == '*' && i + 1 < len && chars[i + 1] == '*' {
            if let Some(end) = find_double_star(&chars, i + 2) {
                let inner: String = chars[i + 2..end].iter().collect();
                if !inner.trim().is_empty() {
                    out.push_str("\\textbf{");
                    out.push_str(&convert_inline_text(&inner, boost_choice_math));
                    out.push('}');
                    i = end + 2;
                    continue;
                }
            }
        }

        // Inline Markdown italic `*...*` (only when tightly wrapped around words)
        if chars[i] == '*' && i + 1 < len && !chars[i + 1].is_whitespace() && chars[i + 1] != '*' {
            if let Some(end) = find_single_star(&chars, i + 1) {
                let inner: String = chars[i + 1..end].iter().collect();
                if !inner.is_empty() && !inner.ends_with(char::is_whitespace) {
                    out.push_str("\\textit{");
                    out.push_str(&convert_inline_text(&inner, boost_choice_math));
                    out.push('}');
                    i = end + 1;
                    continue;
                }
            }
        }

        // Inline code `` `...` ``
        if chars[i] == '`' {
            if let Some(end) = chars[i + 1..].iter().position(|&c| c == '`') {
                let inner: String = chars[i + 1..i + 1 + end].iter().collect();
                out.push_str("\\texttt{");
                out.push_str(&escape_text(&inner));
                out.push('}');
                i = i + 2 + end;
                continue;
            }
        }

        out.push_str(&escape_char(chars[i]));
        i += 1;
    }
    out
}

fn find_double_star(chars: &[char], start: usize) -> Option<usize> {
    let mut j = start;
    while j + 1 < chars.len() {
        if chars[j] == '\n' && j + 1 < chars.len() && chars[j + 1] == '\n' {
            return None;
        }
        if chars[j] == '*' && chars[j + 1] == '*' {
            return Some(j);
        }
        j += 1;
    }
    None
}

fn find_single_star(chars: &[char], start: usize) -> Option<usize> {
    let mut j = start;
    while j < chars.len() {
        if chars[j] == '\n' {
            return None;
        }
        if chars[j] == '*' && (j + 1 >= chars.len() || chars[j + 1] != '*') {
            return Some(j);
        }
        j += 1;
    }
    None
}

fn maybe_boost_math(math: &str, boost: bool) -> String {
    if !boost {
        return math.to_string();
    }
    let needs_display = (math.contains("\\frac")
        || math.contains("\\int")
        || math.contains("\\sum")
        || math.contains("\\lim"))
        && !math.contains("\\displaystyle")
        && !math.contains("\\dfrac");
    if needs_display {
        format!("\\displaystyle {math}")
    } else {
        math.to_string()
    }
}

fn sanitize_math(math: &str) -> String {
    let mut out = String::with_capacity(math.len());
    for c in math.chars() {
        match c {
            '’' | '‘' | '′' => out.push('\''),
            '”' | '“' | '″' => out.push_str("''"),
            '−' => out.push('-'),
            '×' => out.push_str("\\times "),
            '÷' => out.push_str("\\div "),
            '·' => out.push_str("\\cdot "),
            '≤' => out.push_str("\\le "),
            '≥' => out.push_str("\\ge "),
            '≠' => out.push_str("\\neq "),
            '≈' => out.push_str("\\approx "),
            '∞' => out.push_str("\\infty "),
            'π' => out.push_str("\\pi "),
            'θ' => out.push_str("\\theta "),
            '±' => out.push_str("\\pm "),
            '→' => out.push_str("\\to "),
            '°' => out.push_str("^\\circ "),
            other => out.push(other),
        }
    }
    out
}

fn escape_text(text: &str) -> String {
    text.chars().map(escape_char).collect()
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
        '−' => "$-$".into(),
        '≤' => "$\\le$".into(),
        '≥' => "$\\ge$".into(),
        '≠' => "$\\neq$".into(),
        '≈' => "$\\approx$".into(),
        '∞' => "$\\infty$".into(),
        'π' => "$\\pi$".into(),
        'θ' => "$\\theta$".into(),
        '±' => "$\\pm$".into(),
        '×' => "$\\times$".into(),
        '÷' => "$\\div$".into(),
        '→' => "$\\to$".into(),
        '∫' => "$\\int$".into(),
        '°' => "$^\\circ$".into(),
        '’' | '′' => "'".into(),
        '‘' => "`".into(),
        '“' => "``".into(),
        '”' | '″' => "''".into(),
        '—' => "---".into(),
        '–' => "--".into(),
        other => other.to_string(),
    }
}
