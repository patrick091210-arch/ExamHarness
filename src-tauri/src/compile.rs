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

pub fn compile_exam(
    lib: &Library,
    secrets: &dyn SecretStore,
    exam_id: i64,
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

    let engine = detect_engine()?;
    let timeout = lib
        .get_setting("tectonic_timeout_sec")?
        .and_then(|v| v.parse().ok())
        .unwrap_or(120);
    let mut repair_attempts = 0;
    let student = compile_variant(lib, secrets, &exam, "student", &engine, timeout, &mut repair_attempts)?;
    exam = lib.load_exam(exam_id)?;
    let teacher = compile_variant(lib, secrets, &exam, "teacher", &engine, timeout, &mut repair_attempts)?;

    let failed = student.tectonic_status != "succeeded" || teacher.tectonic_status != "succeeded";
    let failing = student
        .failing_question_id
        .or(teacher.failing_question_id);
    lib.set_exam_status(
        exam_id,
        if failed { "draft" } else { "compiled" },
        failing,
    )?;
    Ok(CompileOutcome {
        exam: lib.load_exam(exam_id)?,
        qa,
        student,
        teacher,
        engine,
        repair_attempts,
    })
}

fn compile_variant(
    lib: &Library,
    secrets: &dyn SecretStore,
    exam: &ExamRecord,
    variant: &str,
    engine: &str,
    timeout_sec: u64,
    repair_attempts: &mut i64,
) -> AppResult<CompileRecord> {
    let rendered = render_exam(lib, exam)?;
    let tex_path = if variant == "teacher" {
        rendered.teacher_tex.clone()
    } else {
        rendered.student_tex.clone()
    };
    let mut source = fs::read_to_string(&tex_path)?;
    let mut last_log = String::new();
    for attempt in 0..=3 {
        fs::write(&tex_path, &source)?;
        match run_engine(engine, &rendered.work_dir, &tex_path, timeout_sec) {
            Ok(log) => {
                let pdf_name = tex_path.with_extension("pdf");
                if !pdf_name.exists() {
                    last_log = log;
                } else {
                    let rel = format!(
                        "previews/{}/{}.pdf",
                        exam.uuid,
                        if variant == "teacher" { "teacher" } else { "student" }
                    );
                    let dest = lib.root.join(&rel);
                    if let Some(parent) = dest.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    fs::copy(&pdf_name, &dest)?;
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
            Err(log) => last_log = log,
        }
        if attempt == 3 {
            break;
        }
        *repair_attempts += 1;
        let composer = build_composer(lib, secrets)?;
        source = composer.repair(&source, &last_log)?;
    }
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
    if which("tectonic") {
        return Ok("tectonic".into());
    }
    if which("pdflatex") {
        return Ok("pdflatex".into());
    }
    if which("xelatex") {
        return Ok("xelatex".into());
    }
    Err(AppError::msg(
        "No TeX engine is available. Install Tectonic, or install a TeX distribution with pdflatex.",
    ))
}

fn which(name: &str) -> bool {
    Command::new("which")
        .arg(name)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn run_engine(engine: &str, work_dir: &Path, tex_path: &Path, timeout_sec: u64) -> Result<String, String> {
    let file_name = tex_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("exam.tex");
    let mut command = if engine == "tectonic" {
        let mut cmd = Command::new("tectonic");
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
    let output = run_with_timeout(command, Duration::from_secs(timeout_sec.max(5)))?;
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

fn run_with_timeout(mut command: Command, timeout: Duration) -> Result<std::process::Output, String> {
    let mut child = command
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return child.wait_with_output().map_err(|e| e.to_string()),
            Ok(None) => {
                if start.elapsed() > timeout {
                    let _ = child.kill();
                    return Err("The TeX engine timed out.".into());
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(err) => return Err(err.to_string()),
        }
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
