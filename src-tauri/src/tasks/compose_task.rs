use super::errors::action;
use super::event::{TaskStat, TaskSummary, TaskType};
use super::runtime::{open_task_library, TaskContext, TaskRegistry};
use crate::compose::compose_exam;
use crate::error::{AppError, AppResult};
use crate::keychain::SecretStore;
use crate::models::ComposeRequest;
use std::path::PathBuf;
use std::sync::Arc;

pub fn run_compose_task(
    root: PathBuf,
    secrets: Arc<dyn SecretStore>,
    request: ComposeRequest,
    registry: Arc<TaskRegistry>,
    task_id: String,
) {
    let cancel = registry
        .cancel_token(&task_id)
        .unwrap_or_else(|| registry.register(&task_id));
    let mut ctx = TaskContext::new(task_id, TaskType::ExamCompose, 6, cancel, registry);
    let result = (|| -> AppResult<TaskSummary> {
        let lib = open_task_library(&root)?;
        ctx.checkpoint()?;
        ctx.begin_stage(0, "understand", "理解组卷需求", 0.0, 5.0, "正在理解组卷要求");
        ctx.checkpoint()?;
        ctx.begin_stage(1, "retrieve", "检索匹配题目", 5.0, 15.0, "正在检索匹配题目");
        ctx.heartbeat("正在检索题库");
        ctx.checkpoint()?;
        ctx.begin_stage(2, "balance", "平衡难度与考点", 20.0, 20.0, "正在挑选难度和考点分布最均衡的组合");
        let exam = compose_exam(&lib, secrets.as_ref(), &request)?;
        ctx.progress_items(
            exam.items.len() as u32,
            exam.items.len().max(1) as u32,
            "道题",
            &format!("已选出 {} 道题", exam.items.len()),
        );
        ctx.checkpoint()?;
        ctx.begin_stage(3, "check", "校验公式与图片排版", 40.0, 10.0, "正在检查公式和配图");
        ctx.checkpoint()?;
        ctx.begin_stage(4, "typeset", "生成高清 PDF 试卷", 50.0, 45.0, "正在排版学生卷");
        ctx.heartbeat("正在排版，请稍候");
        let cancel_flag = ctx.cancel.clone();
        let ctx_ptr = &mut ctx as *mut TaskContext;
        let repairs: std::cell::RefCell<Vec<String>> = std::cell::RefCell::new(Vec::new());
        let outcome = {
            let cancel = || cancel_flag.is_cancelled();
            let mut on_tick = |tick: crate::compile::CompileTick| {
                let ctx = unsafe { &mut *ctx_ptr };
                if tick.repair {
                    repairs.borrow_mut().push(tick.message.clone());
                    ctx.retrying(tick.attempt, 3, &tick.message);
                } else {
                    ctx.heartbeat(&tick.message);
                }
            };
            let mut control = crate::compile::CompileControl {
                cancel: &cancel,
                on_tick: &mut on_tick,
            };
            crate::compile::compile_exam_with(&lib, secrets.as_ref(), exam.id, &mut control)?
        };
        let repairs = repairs.into_inner();
        if outcome.student.tectonic_status != "succeeded" {
            return Err(AppError::msg(
                "Tectonic could not compile this exam. The log names the first error.",
            ));
        }
        ctx.begin_stage(5, "done", "完成", 95.0, 5.0, "试卷已生成");
        Ok(TaskSummary {
            headline: repair_headline(&outcome),
            stats: repair_stats(&outcome, &repairs),
            next_actions: repair_actions(&outcome),
        })
    })();
    finish(&mut ctx, result);
}

pub fn run_export_task(
    root: PathBuf,
    secrets: Arc<dyn SecretStore>,
    exam_id: i64,
    dest_dir: Option<PathBuf>,
    registry: Arc<TaskRegistry>,
    task_id: String,
) {
    let cancel = registry
        .cancel_token(&task_id)
        .unwrap_or_else(|| registry.register(&task_id));
    let mut ctx = TaskContext::new(task_id, TaskType::PdfExport, 3, cancel, registry);
    let result = (|| -> AppResult<TaskSummary> {
        let lib = open_task_library(&root)?;
        ctx.checkpoint()?;
        ctx.begin_stage(0, "ensure", "确认试卷已排版", 0.0, 40.0, "正在确认试卷已排版");
        ctx.heartbeat("如有改动会先重新排版");
        ctx.checkpoint()?;
        let cancel_flag = ctx.cancel.clone();
        if cancel_flag.is_cancelled() {
            return Err(AppError::Cancelled);
        }
        let ctx_ptr = &mut ctx as *mut TaskContext;
        let outcome = {
            let cancel = || cancel_flag.is_cancelled();
            let mut on_tick = |tick: crate::compile::CompileTick| {
                let ctx = unsafe { &mut *ctx_ptr };
                if tick.repair {
                    ctx.retrying(tick.attempt, 3, &tick.message);
                } else {
                    ctx.heartbeat(&tick.message);
                }
            };
            let mut control = crate::compile::CompileControl {
                cancel: &cancel,
                on_tick: &mut on_tick,
            };
            crate::export::export_exam_with(&lib, secrets.as_ref(), exam_id, &mut control)?
        };
        if cancel_flag.is_cancelled() {
            return Err(AppError::Cancelled);
        }
        ctx.checkpoint()?;
        ctx.begin_stage(1, "write", "写入 PDF", 40.0, 50.0, "正在写入 PDF");
        let mut saved = outcome.student_pdf.clone();
        if let Some(dir) = dest_dir {
            std::fs::create_dir_all(&dir)?;
            let student = dir.join("学生卷.pdf");
            let teacher = dir.join("解析卷.pdf");
            std::fs::copy(&outcome.student_pdf, &student)?;
            std::fs::copy(&outcome.teacher_pdf, &teacher)?;
            saved = student.to_string_lossy().to_string();
        }
        ctx.progress_items(2, 2, "份", "学生卷和解析卷已写入");
        ctx.begin_stage(2, "done", "导出完成", 90.0, 10.0, "导出完成");
        Ok(TaskSummary {
            headline: "已导出学生卷和解析卷".into(),
            stats: vec![TaskStat {
                label: "位置".into(),
                value: saved,
                tone: None,
            }],
            next_actions: vec![action("reveal_in_finder", "在访达中显示")],
        })
    })();
    finish(&mut ctx, result);
}

pub fn run_compile_task(
    root: PathBuf,
    secrets: Arc<dyn SecretStore>,
    exam_id: i64,
    registry: Arc<TaskRegistry>,
    task_id: String,
) {
    let cancel = registry
        .cancel_token(&task_id)
        .unwrap_or_else(|| registry.register(&task_id));
    let mut ctx = TaskContext::new(task_id, TaskType::ExamCompose, 6, cancel, registry);
    let result = (|| -> AppResult<TaskSummary> {
        let lib = open_task_library(&root)?;
        ctx.checkpoint()?;
        ctx.begin_stage(4, "typeset", "生成高清 PDF 试卷", 50.0, 45.0, "正在排版学生卷");
        ctx.heartbeat("正在排版，请稍候");
        let cancel_flag = ctx.cancel.clone();
        let ctx_ptr = &mut ctx as *mut TaskContext;
        let repairs: std::cell::RefCell<Vec<String>> = std::cell::RefCell::new(Vec::new());
        let outcome = {
            let cancel = || cancel_flag.is_cancelled();
            let mut on_tick = |tick: crate::compile::CompileTick| {
                let ctx = unsafe { &mut *ctx_ptr };
                if tick.repair {
                    repairs.borrow_mut().push(tick.message.clone());
                    ctx.retrying(tick.attempt, 3, &tick.message);
                } else {
                    ctx.heartbeat(&tick.message);
                }
            };
            let mut control = crate::compile::CompileControl {
                cancel: &cancel,
                on_tick: &mut on_tick,
            };
            crate::compile::compile_exam_with(&lib, secrets.as_ref(), exam_id, &mut control)?
        };
        let repairs = repairs.into_inner();
        if outcome.student.tectonic_status != "succeeded" {
            return Err(AppError::msg(
                "Tectonic could not compile this exam. The log names the first error.",
            ));
        }
        ctx.begin_stage(5, "done", "完成", 95.0, 5.0, "试卷已生成");
        Ok(TaskSummary {
            headline: repair_headline(&outcome),
            stats: repair_stats(&outcome, &repairs),
            next_actions: repair_actions(&outcome),
        })
    })();
    finish(&mut ctx, result);
}

fn repair_headline(outcome: &crate::models::CompileOutcome) -> String {
    if let Some(note) = outcome.repaired_notes.first() {
        if let Some(n) = note.question_number {
            return format!("自动修复了第 {n} 题");
        }
        return "已自动修复排版问题".into();
    }
    format!("试卷已生成 · {} 道题", outcome.exam.items.len())
}

fn repair_stats(outcome: &crate::models::CompileOutcome, repairs: &[String]) -> Vec<TaskStat> {
    let mut stats = vec![TaskStat {
        label: "自动修复".into(),
        value: outcome.repair_attempts.to_string(),
        tone: None,
    }];
    for note in &outcome.repaired_notes {
        stats.push(TaskStat {
            label: "修复".into(),
            value: match note.question_number {
                Some(n) => format!("第 {n} 题"),
                None => "公式".into(),
            },
            tone: Some("review".into()),
        });
    }
    for note in repairs {
        stats.push(TaskStat {
            label: "过程".into(),
            value: note.clone(),
            tone: Some("review".into()),
        });
    }
    stats
}

fn repair_actions(outcome: &crate::models::CompileOutcome) -> Vec<crate::tasks::SuggestedAction> {
    let mut actions = Vec::new();
    if let Some(note) = outcome.repaired_notes.first() {
        actions.push(super::errors::action_with(
            "view_change",
            "查看改动",
            serde_json::json!({
                "questionNumber": note.question_number,
                "before": note.before,
                "after": note.after,
            }),
        ));
    }
    actions.push(action("export_student", "导出学生卷"));
    actions.push(action("export_teacher", "导出解析卷"));
    actions
}

fn finish(ctx: &mut TaskContext, result: AppResult<TaskSummary>) {
    match result {
        Ok(summary) => ctx.complete("完成", summary),
        Err(AppError::Cancelled) => ctx.cancelled("已取消，没有改动试卷。"),
        Err(err) => ctx.fail(&err, None),
    }
}
