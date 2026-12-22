use crate::compose::build_composer;
use crate::db::Library;
use crate::error::{AppError, AppResult};
use crate::keychain::SecretStore;
use crate::latex::render_exam;
use crate::models::{CompileOutcome, CompileRecord, ExamRecord};
use crate::qa::run_qa;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// Progress from a compile. `repair` is set while LaTeX is being repaired.
#[derive(Debug, Clone)]
pub struct CompileTick {
    pub variant: String,
    pub attempt: u8,
    pub repair: bool,
    pub question_number: Option<usize>,
    pub message: String,
}

pub struct CompileControl<'a> {
    pub cancel: &'a dyn Fn() -> bool,
    pub on_tick: &'a mut dyn FnMut(CompileTick),
}

static LAST_COMPILE: std::sync::Mutex<Option<CompileOutcome>> = std::sync::Mutex::new(None);

pub fn latest_compile_outcome(lib: &Library, exam_id: i64) -> AppResult<CompileOutcome> {
    if let Some(last) = LAST_COMPILE.lock().unwrap().clone() {
        if last.exam.id == exam_id {
            let mut last = last;
            last.exam = lib.load_exam(exam_id)?;
            return Ok(last);
        }
    }
    let exam = lib.load_exam(exam_id)?;
    let qa = run_qa(lib, &exam)?;
    let student = lib
        .latest_compile(exam_id, "student")?
        .ok_or_else(|| AppError::msg("还没有生成预览。"))?;
    let teacher = lib
        .latest_compile(exam_id, "teacher")?
        .ok_or_else(|| AppError::msg("还没有生成预览。"))?;
    Ok(CompileOutcome {
        exam,
        qa,
        student,
        teacher,
        engine: detect_engine_for(lib).unwrap_or_else(|_| "tectonic".into()),
        repair_attempts: 0,
        repaired_notes: Vec::new(),
    })
}

pub fn compile_exam(
    lib: &Library,
    secrets: &dyn SecretStore,
    exam_id: i64,
) -> AppResult<CompileOutcome> {
    let cancel = || false;
    let mut on_tick = |_: CompileTick| {};
    let mut control = CompileControl {
        cancel: &cancel,
        on_tick: &mut on_tick,
    };
    compile_exam_with(lib, secrets, exam_id, &mut control)
}

pub fn compile_exam_with(
    lib: &Library,
    secrets: &dyn SecretStore,
    exam_id: i64,
    control: &mut CompileControl<'_>,
) -> AppResult<CompileOutcome> {
    let mut exam = lib.load_exam(exam_id)?;
    if exam.items.is_empty() {
        return Err(AppError::msg("Add questions before compiling a preview."));
    }
    let qa = run_qa(lib, &exam)?;
    if !qa.ok {
        let failing = qa.issues.iter().find_map(|issue| issue.question_id);
        lib.set_exam_status(exam_id, "draft", failing)?;
        return Err(AppError::msg(format!(
            "QA found {} issue(s). {}",
            qa.issues.len(),
            qa.issues
                .first()
                .map(|i| i.message.as_str())
                .unwrap_or("Fix the exam and compile again.")
        )));
    }

    let engine = detect_engine_for(lib)?;
    let timeout = lib
        .get_setting("tectonic_timeout_sec")?
        .and_then(|v| v.parse().ok())
        .unwrap_or(120);
    let mut repair_attempts = 0;
    let mut repaired_notes = Vec::new();
    let student = compile_variant(
        lib,
        secrets,
        &exam,
        "student",
        &engine,
        timeout,
        &mut repair_attempts,
        &mut repaired_notes,
        control,
    )?;
    exam = lib.load_exam(exam_id)?;
    let teacher = compile_variant(
        lib,
        secrets,
        &exam,
        "teacher",
        &engine,
        timeout,
        &mut repair_attempts,
        &mut repaired_notes,
        control,
    )?;

    let failed = student.tectonic_status != "succeeded" || teacher.tectonic_status != "succeeded";
    let failing = student
        .failing_question_id
        .or(teacher.failing_question_id);
    lib.set_exam_status(
        exam_id,
        if failed { "draft" } else { "compiled" },
        failing,
    )?;
    if !failed && !repaired_notes.is_empty() {
        persist_successful_repairs(lib, &lib.load_exam(exam_id)?, &repaired_notes)?;
    }
    let outcome = CompileOutcome {
        exam: lib.load_exam(exam_id)?,
        qa,
        student,
        teacher,
        engine,
        repair_attempts,
        repaired_notes,
    };
    *LAST_COMPILE.lock().unwrap() = Some(outcome.clone());
    Ok(outcome)
}

fn compile_variant(
    lib: &Library,
    secrets: &dyn SecretStore,
    exam: &ExamRecord,
    variant: &str,
    engine: &str,
    timeout_sec: u64,
    repair_attempts: &mut i64,
    repaired_notes: &mut Vec<crate::models::RepairNote>,
    control: &mut CompileControl<'_>,
) -> AppResult<CompileRecord> {
    let rendered = render_exam(lib, exam)?;
    let tex_path = if variant == "teacher" {
        rendered.teacher_tex.clone()
    } else {
        rendered.student_tex.clone()
    };
    let mut source = fs::read_to_string(&tex_path)?;
    let mut last_log = String::new();
    // Keep the previous preview until this compile succeeds, so a cancel or a
    // failure leaves the last good PDF in place.
    let rel = format!(
        "previews/{}/{}.pdf",
        exam.uuid,
        if variant == "teacher" { "teacher" } else { "student" }
    );
    let dest = lib.root.join(&rel);
    let previous = dest.with_extension("pdf.prev");
    if dest.exists() {
        let _ = fs::copy(&dest, &previous);
    }
    for attempt in 0..=3 {
        if (control.cancel)() {
            restore_preview(&dest, &previous);
            return Err(AppError::Cancelled);
        }
        (control.on_tick)(CompileTick {
            variant: variant.into(),
            attempt: attempt as u8,
            repair: false,
            question_number: None,
            message: format!("正在排版{}", if variant == "teacher" { "解析卷" } else { "学生卷" }),
        });
        fs::write(&tex_path, &source)?;
        match run_engine_cancellable(engine, &rendered.work_dir, &tex_path, timeout_sec, control.cancel) {
            Ok(log) => {
                let pdf_name = tex_path.with_extension("pdf");
                if !pdf_name.exists() {
                    last_log = log;
                } else {
                    if let Some(parent) = dest.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    fs::copy(&pdf_name, &dest)?;
                    let _ = fs::remove_file(&previous);
                    let id = lib.insert_compile(
                        exam.id,
                        "succeeded",
                        Some(&rel),
                        Some(&log),
                        variant,
                        engine,
                        None,
                    )?;
                    return lib.load_compile(id);
                }
            }
            Err(log) => {
                if (control.cancel)() || log.contains("cancelled") {
                    restore_preview(&dest, &previous);
                    return Err(AppError::Cancelled);
                }
                last_log = log;
            }
        }
        if attempt == 3 {
            break;
        }
        *repair_attempts += 1;
        let qn = question_number_from_log(&last_log, exam);
        (control.on_tick)(CompileTick {
            variant: variant.into(),
            attempt: (attempt + 1) as u8,
            repair: true,
            question_number: qn,
            message: match qn {
                Some(n) => format!("第 {n} 题公式有误，正在自动修复（第 {}/3 次）", attempt + 1),
                None => format!("公式有误，正在自动修复（第 {}/3 次）", attempt + 1),
            },
        });
        if (control.cancel)() {
            restore_preview(&dest, &previous);
            return Err(AppError::Cancelled);
        }
        let composer = build_composer(lib, secrets)?;
        // The repair request cannot be interrupted mid-flight; its result is
        // discarded if the task was cancelled while it ran.
        let before = source.clone();
        let repaired = composer.repair(&source, &last_log);
        if (control.cancel)() {
            restore_preview(&dest, &previous);
            return Err(AppError::Cancelled);
        }
        source = repaired?;
        let (before_excerpt, after_excerpt) = diff_excerpt(&before, &source);
        repaired_notes.push(crate::models::RepairNote {
            question_number: qn,
            before: before_excerpt,
            after: after_excerpt,
        });
    }
    restore_preview(&dest, &previous);
    let failing = failing_question_from_log(&last_log, exam);
    let id = lib.insert_compile(
        exam.id,
        "failed",
        None,
        Some(&last_log),
        variant,
        engine,
        failing,
    )?;
    lib.load_compile(id)
}

pub fn detect_engine() -> AppResult<String> {
    detect_engine_with("auto")
}

pub fn detect_engine_for(lib: &Library) -> AppResult<String> {
    let pref = lib
        .get_setting("compile_engine")?
        .unwrap_or_else(|| "auto".into());
    detect_engine_with(&pref)
}

pub fn detect_engine_with(preference: &str) -> AppResult<String> {
    match preference {
        "xelatex" => {
            if system_engine("xelatex").is_some() {
                Ok("xelatex".into())
            } else {
                Err(AppError::msg(
                    "XeLaTeX is not installed. Choose Tectonic, or install a TeX distribution that provides xelatex.",
                ))
            }
        }
        "tectonic" => {
            if tectonic_binary().is_some() {
                Ok("tectonic".into())
            } else {
                Err(AppError::msg(
                    "Tectonic is not available. Reinstall APForge, or switch Compile settings to system XeLaTeX.",
                ))
            }
        }
        "pdflatex" => {
            if system_engine("pdflatex").is_some() {
                Ok("pdflatex".into())
            } else {
                Err(AppError::msg(
                    "pdflatex is not installed. Choose Tectonic, or install a TeX distribution.",
                ))
            }
        }
        _ => {
            if tectonic_binary().is_some() {
                return Ok("tectonic".into());
            }
            if system_engine("pdflatex").is_some() {
                return Ok("pdflatex".into());
            }
            if system_engine("xelatex").is_some() {
                return Ok("xelatex".into());
            }
            Err(AppError::msg(
                "No TeX engine is available. APForge bundles Tectonic; if it is missing, install XeLaTeX and choose it in Settings › Compile.",
            ))
        }
    }
}

pub fn engine_availability() -> EngineAvailability {
    EngineAvailability {
        tectonic: tectonic_binary().is_some(),
        xelatex: system_engine("xelatex").is_some(),
        pdflatex: system_engine("pdflatex").is_some(),
        tectonic_path: tectonic_binary().map(|p| p.display().to_string()),
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct EngineAvailability {
    pub tectonic: bool,
    pub xelatex: bool,
    pub pdflatex: bool,
    pub tectonic_path: Option<String>,
}

pub fn tectonic_binary() -> Option<PathBuf> {
    if let Ok(explicit) = std::env::var("APFORGE_TECTONIC") {
        if let Some(path) = existing_file(PathBuf::from(explicit)) {
            return Some(path);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for name in ["tectonic", "tectonic-aarch64-apple-darwin"] {
                if let Some(path) = existing_file(dir.join(name)) {
                    return Some(path);
                }
            }
        }
    }
    for root in tectonic_dev_roots() {
        for name in ["tectonic-aarch64-apple-darwin", "tectonic"] {
            if let Some(path) = existing_file(root.join(name)) {
                return Some(path);
            }
        }
    }
    system_engine("tectonic").and_then(existing_file)
}

fn existing_file(path: PathBuf) -> Option<PathBuf> {
    if path.is_file() {
        Some(path.canonicalize().unwrap_or(path))
    } else {
        None
    }
}

fn tectonic_dev_roots() -> Vec<PathBuf> {
    let mut roots = vec![
        PathBuf::from("binaries"),
        PathBuf::from("src-tauri/binaries"),
    ];
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        roots.push(PathBuf::from(manifest).join("binaries"));
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.parent().map(Path::to_path_buf);
        for _ in 0..6 {
            let Some(current) = dir else { break };
            roots.push(current.join("binaries"));
            roots.push(current.join("src-tauri").join("binaries"));
            dir = current.parent().map(Path::to_path_buf);
        }
    }
    roots
}

fn system_engine(name: &str) -> Option<PathBuf> {
    if let Ok(output) = Command::new("which").arg(name).output() {
        if output.status.success() {
            let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !path.is_empty() {
                return Some(PathBuf::from(path));
            }
        }
    }
    None
}

fn restore_preview(dest: &Path, previous: &Path) {
    if previous.exists() {
        let _ = fs::copy(previous, dest);
        let _ = fs::remove_file(previous);
    }
}

fn persist_successful_repairs(
    lib: &Library,
    exam: &ExamRecord,
    notes: &[crate::models::RepairNote],
) -> AppResult<()> {
    for note in notes {
        let Some(number) = note.question_number else {
            continue;
        };
        let Some(item) = exam.items.get(number.saturating_sub(1)) else {
            continue;
        };
        let question = lib.load_question(item.question_id)?;
        let stem = repair_markdown(&question.stem_md);
        let mut choices = question.choices.clone();
        let mut changed = stem != question.stem_md;
        for choice in &mut choices {
            let next = repair_markdown(&choice.text_md);
            if next != choice.text_md {
                choice.text_md = next;
                changed = true;
            }
        }
        if changed {
            lib.update_question(&crate::models::QuestionEdit {
                id: question.id,
                subject_id: question.subject_id,
                kind: question.kind.clone(),
                stem_md: stem,
                choices,
                answer_key: question.answer_key.clone(),
                scoring_notes_md: question.scoring_notes_md.clone(),
                explanation_md: question.explanation_md.clone(),
                unit: question.unit.clone(),
                skill: question.skill.clone(),
                difficulty: question.difficulty,
                tags: question.tags.clone(),
                source_year: question.source_year,
                alt_text: question.images.first().and_then(|image| image.alt_text.clone()),
            })?;
        } else if markdown_still_broken(&question.stem_md) {
            lib.set_question_status(question.id, "needs_review")?;
        }
    }
    Ok(())
}

pub fn repair_markdown(source: &str) -> String {
    let mut out = source.to_string();
    if out.contains("\\dfrac{1}{2") && !out.contains("\\dfrac{1}{2}") {
        out = out.replace("\\dfrac{1}{2", "\\dfrac{1}{2}");
    }
    if out.matches('$').count() % 2 == 1 {
        out.push('$');
    }
    let mut depth = 0i32;
    for ch in out.chars() {
        if ch == '{' {
            depth += 1;
        } else if ch == '}' {
            depth -= 1;
        }
    }
    while depth > 0 {
        out.push('}');
        depth -= 1;
    }
    out
}

fn markdown_still_broken(source: &str) -> bool {
    source.matches('{').count() != source.matches('}').count() || source.matches('$').count() % 2 == 1
}

fn diff_excerpt(before: &str, after: &str) -> (String, String) {
    let b_lines: Vec<&str> = before.lines().collect();
    let a_lines: Vec<&str> = after.lines().collect();
    for (b, a) in b_lines.iter().zip(a_lines.iter()) {
        if b != a {
            return (
                b.chars().take(200).collect(),
                a.chars().take(200).collect(),
            );
        }
    }
    if b_lines.len() != a_lines.len() {
        let idx = b_lines.len().min(a_lines.len());
        return (
            b_lines
                .get(idx)
                .copied()
                .unwrap_or("")
                .chars()
                .take(200)
                .collect(),
            a_lines
                .get(idx)
                .copied()
                .unwrap_or("")
                .chars()
                .take(200)
                .collect(),
        );
    }
    (excerpt_change(before), excerpt_change(after))
}

fn excerpt_change(source: &str) -> String {
    source
        .lines()
        .find(|line| line.contains("dfrac") || line.contains("frac"))
        .unwrap_or_else(|| source.lines().find(|line| line.contains('$')).unwrap_or(""))
        .chars()
        .take(160)
        .collect()
}

fn question_number_from_log(log: &str, exam: &ExamRecord) -> Option<usize> {
    if let Some(index) = exam
        .items
        .iter()
        .position(|item| log.contains(&format!("QID:{}", item.question_id)))
    {
        return Some(index + 1);
    }
    exam.items.iter().position(|item| {
        let stem = item.question.stem_md.as_str();
        stem.matches('{').count() != stem.matches('}').count() || stem.matches('$').count() % 2 == 1
    }).map(|index| index + 1)
}

fn run_engine(engine: &str, work_dir: &Path, tex_path: &Path, timeout_sec: u64) -> Result<String, String> {
    run_engine_cancellable(engine, work_dir, tex_path, timeout_sec, &|| false)
}

fn run_engine_cancellable(
    engine: &str,
    work_dir: &Path,
    tex_path: &Path,
    timeout_sec: u64,
    cancel: &dyn Fn() -> bool,
) -> Result<String, String> {
    let file_name = tex_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("exam.tex");
    let mut command = if engine == "tectonic" {
        let binary = tectonic_binary().ok_or_else(|| {
            "Tectonic is not available. Reinstall APForge, or switch Compile settings to system XeLaTeX.".to_string()
        })?;
        let mut cmd = Command::new(binary);
        cmd.arg("--outdir").arg(work_dir).arg(file_name);
        cmd
    } else {
        let mut cmd = Command::new(engine);
        cmd.arg("-interaction=nonstopmode")
            .arg("-halt-on-error")
            .arg(file_name);
        cmd
    };
    command.current_dir(work_dir);
    let output = run_with_timeout_cancel(command, Duration::from_secs(timeout_sec.max(5)), cancel)?;
    let log = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    if output.status.success() {
        Ok(log)
    } else {
        Err(log)
    }
}

pub(crate) fn run_with_timeout(command: Command, timeout: Duration) -> Result<std::process::Output, String> {
    run_with_timeout_cancel(command, timeout, &|| false)
}

fn run_with_timeout_cancel(
    mut command: Command,
    timeout: Duration,
    cancel: &dyn Fn() -> bool,
) -> Result<std::process::Output, String> {
    let mut child = command
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    // Drain both pipes while waiting: an engine that fills a pipe buffer blocks until it is read.
    let stdout = child.stdout.take().map(drain_pipe);
    let stderr = child.stderr.take().map(drain_pipe);
    let start = std::time::Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if cancel() {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("cancelled".into());
                }
                if start.elapsed() > timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("The TeX engine timed out.".into());
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(err) => return Err(err.to_string()),
        }
    };
    Ok(std::process::Output {
        status,
        stdout: join_pipe(stdout)?,
        stderr: join_pipe(stderr)?,
    })
}

fn drain_pipe<R: std::io::Read + Send + 'static>(
    mut pipe: R,
) -> std::thread::JoinHandle<std::io::Result<Vec<u8>>> {
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        pipe.read_to_end(&mut buf)?;
        Ok(buf)
    })
}

fn join_pipe(
    handle: Option<std::thread::JoinHandle<std::io::Result<Vec<u8>>>>,
) -> Result<Vec<u8>, String> {
    match handle {
        None => Ok(Vec::new()),
        Some(handle) => handle
            .join()
            .map_err(|_| "Reading the TeX engine output failed.".to_string())?
            .map_err(|e| e.to_string()),
    }
}

fn failing_question_from_log(log: &str, exam: &ExamRecord) -> Option<i64> {
    for item in &exam.items {
        let marker = format!("QID:{}", item.question_id);
        if log.contains(&marker) {
            return Some(item.question_id);
        }
    }
    exam.items.first().map(|item| item.question_id)
}

pub fn pdf_data_url(lib: &Library, exam_id: i64, variant: &str) -> AppResult<Option<String>> {
    let Some(compile) = lib.latest_compile(exam_id, variant)? else {
        return Ok(None);
    };
    let Some(rel) = compile.pdf_rel_path else {
        return Ok(None);
    };
    let path = lib.root.join(rel);
    if !path.exists() {
        return Ok(None);
    }
    let bytes = fs::read(path)?;
    let b64 = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, bytes);
    Ok(Some(format!("data:application/pdf;base64,{b64}")))
}

#[allow(dead_code)]
fn _pdf_path(root: &Path, rel: &str) -> PathBuf {
    root.join(rel)
}
