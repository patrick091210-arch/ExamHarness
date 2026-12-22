use super::event::{TaskStat, TaskSummary, TaskType};
use super::runtime::{open_task_library, TaskContext, TaskRegistry};
use crate::error::{AppError, AppResult};
use crate::keychain::SecretStore;
use std::path::PathBuf;
use std::sync::Arc;

pub fn run_reindex_task(
    root: PathBuf,
    secrets: Arc<dyn SecretStore>,
    registry: Arc<TaskRegistry>,
    task_id: String,
) {
    let cancel = registry
        .cancel_token(&task_id)
        .unwrap_or_else(|| registry.register(&task_id));
    let mut ctx = TaskContext::new(task_id, TaskType::IndexEmbed, 3, cancel, registry);
    let result = (|| -> AppResult<TaskSummary> {
        let lib = open_task_library(&root)?;
        ctx.checkpoint()?;
        ctx.begin_stage(0, "prepare", "检查需要索引的题目", 0.0, 10.0, "正在统计已入库题目");
        let ids = lib.approved_question_ids()?;
        let total = ids.len() as u32;
        if total == 0 {
            ctx.begin_stage(2, "done", "索引完成", 95.0, 5.0, "题库里还没有已入库的题目");
            return Ok(TaskSummary {
                headline: "题库为空，无需重建索引".into(),
                stats: vec![TaskStat {
                    label: "题目".into(),
                    value: "0".into(),
                    tone: None,
                }],
                next_actions: Vec::new(),
            });
        }
        ctx.progress_items(total, total, "道题", &format!("共 {total} 道已入库题目"));
        ctx.checkpoint()?;

        ctx.begin_stage(1, "embed", "生成智能搜索向量", 10.0, 85.0, "正在生成搜索向量");
        let mut updated = 0u32;
        for (index, qid) in ids.iter().enumerate() {
            ctx.checkpoint()?;
            crate::embed::embed_question(&lib, secrets.as_ref(), *qid)?;
            updated += 1;
            ctx.progress_items(
                (index + 1) as u32,
                total,
                "道题",
                &format!("已完成 {} / {total} 道题", index + 1),
            );
        }
        let dims = lib
            .get_setting("embedding_dimensions")?
            .unwrap_or_else(|| "—".into());
        let model = crate::embed::active_model_name(&lib)?;

        ctx.begin_stage(2, "done", "索引完成", 95.0, 5.0, "智能搜索索引已更新");
        Ok(TaskSummary {
            headline: format!("索引已更新 · {updated} 道题"),
            stats: vec![
                TaskStat {
                    label: "模型".into(),
                    value: model,
                    tone: None,
                },
                TaskStat {
                    label: "维度".into(),
                    value: dims,
                    tone: Some("ok".into()),
                },
            ],
            next_actions: Vec::new(),
        })
    })();

    match result {
        Ok(summary) => ctx.complete("索引已更新", summary),
        Err(AppError::Cancelled) => ctx.cancelled("已取消重建索引。"),
        Err(err) => ctx.fail(&err, Some("embedding")),
    }
}
