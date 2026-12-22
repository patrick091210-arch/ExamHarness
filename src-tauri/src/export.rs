use crate::db::Library;
use crate::error::{AppError, AppResult};
use crate::keychain::SecretStore;
use crate::latex::render_exam;
use crate::models::ExportOutcome;
use std::fs;
use std::io::Write;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

pub fn export_exam(
    lib: &Library,
    secrets: &dyn SecretStore,
    exam_id: i64,
) -> AppResult<ExportOutcome> {
    let cancel = || false;
    let mut on_tick = |_: crate::compile::CompileTick| {};
    let mut control = crate::compile::CompileControl {
        cancel: &cancel,
        on_tick: &mut on_tick,
    };
    export_exam_with(lib, secrets, exam_id, &mut control)
}

pub fn export_exam_with(
    lib: &Library,
    secrets: &dyn SecretStore,
    exam_id: i64,
    control: &mut crate::compile::CompileControl<'_>,
) -> AppResult<ExportOutcome> {
    let mut exam = lib.load_exam(exam_id)?;
    let student_ready = lib
        .latest_compile(exam_id, "student")?
        .and_then(|c| c.pdf_rel_path)
        .map(|rel| lib.root.join(rel).exists())
        .unwrap_or(false);
    if (exam.status != "compiled" && exam.status != "exported") || !student_ready {
        if (control.cancel)() {
            return Err(crate::error::AppError::Cancelled);
        }
        crate::compile::compile_exam_with(lib, secrets, exam_id, control)?;
        exam = lib.load_exam(exam_id)?;
    }
    if exam.status != "compiled" && exam.status != "exported" {
        return Err(AppError::msg(
            "Compile the exam before export. The compile log names the first error.",
        ));
    }
    // Preserve the exact .tex files that succeeded during compilation (including
    // any automatic LaTeX repairs) rather than overwriting them with an unrepaired render.
    let work_dir = lib.root.join("compiles").join(&exam.uuid);
    let student_tex = work_dir.join("student.tex");
    let teacher_tex = work_dir.join("teacher.tex");
    let (student_tex, teacher_tex, figures_dir) = if student_tex.exists() && teacher_tex.exists() {
        (student_tex, teacher_tex, work_dir.join("figures"))
    } else {
        let rendered = render_exam(lib, &exam)?;
        (
            rendered.student_tex,
            rendered.teacher_tex,
            rendered.work_dir.join("figures"),
        )
    };
    let export_dir = lib.root.join("exports").join(&exam.uuid);
    fs::create_dir_all(&export_dir)?;
    let student_src = lib
        .latest_compile(exam_id, "student")?
        .and_then(|c| c.pdf_rel_path)
        .ok_or_else(|| AppError::msg("Student PDF is missing. Compile Preview first."))?;
    let teacher_src = lib
        .latest_compile(exam_id, "teacher")?
        .and_then(|c| c.pdf_rel_path)
        .ok_or_else(|| AppError::msg("Teacher PDF is missing. Compile Preview first."))?;
    let student_pdf = export_dir.join("student.pdf");
    let teacher_pdf = export_dir.join("teacher.pdf");
    fs::copy(lib.root.join(&student_src), &student_pdf)?;
    fs::copy(lib.root.join(&teacher_src), &teacher_pdf)?;

    let zip_path = export_dir.join("exam-latex.zip");
    let file = fs::File::create(&zip_path)?;
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default();
    zip.start_file("student.tex", opts)?;
    zip.write_all(&fs::read(&student_tex)?)?;
    zip.start_file("teacher.tex", opts)?;
    zip.write_all(&fs::read(&teacher_tex)?)?;
    if figures_dir.exists() {
        for entry in fs::read_dir(&figures_dir)? {
            let entry = entry?;
            if entry.file_type()?.is_file() {
                let name = format!("figures/{}", entry.file_name().to_string_lossy());
                zip.start_file(name, opts)?;
                zip.write_all(&fs::read(entry.path())?)?;
            }
        }
    }
    zip.finish()?;
    lib.set_exam_status(exam_id, "exported", None)?;
    Ok(ExportOutcome {
        exam: lib.load_exam(exam_id)?,
        student_pdf: student_pdf.to_string_lossy().to_string(),
        teacher_pdf: teacher_pdf.to_string_lossy().to_string(),
        latex_zip: zip_path.to_string_lossy().to_string(),
    })
}
