use super::event::{RecoverableError, SuggestedAction};
use crate::error::AppError;

pub fn action(id: &str, label: &str) -> SuggestedAction {
    SuggestedAction {
        id: id.to_string(),
        label: label.to_string(),
        payload: None,
    }
}

pub fn action_with(id: &str, label: &str, payload: serde_json::Value) -> SuggestedAction {
    SuggestedAction {
        id: id.to_string(),
        label: label.to_string(),
        payload: Some(payload),
    }
}

/// Turns a backend error into a message a teacher can act on. The raw text is
/// kept for the technical details area only.
pub fn classify(err: &AppError, service_hint: Option<&str>) -> RecoverableError {
    let raw = err.to_string();
    let lower = raw.to_lowercase();
    let (code, message, primary, secondary): (&str, String, SuggestedAction, Option<SuggestedAction>) =
        if let Some(id_str) = lower.strip_prefix("duplicate import ") {
            let import_id = id_str.trim().parse::<i64>().ok();
            (
                "import.duplicate",
                "这份文件已经导入过。".into(),
                action_with(
                    "open_duplicate_import",
                    "打开那次导入",
                    serde_json::json!({ "importId": import_id }),
                ),
                Some(action("force_reimport", "仍然导入")),
            )
        } else if lower.contains("mineru api key") {
            (
                "mineru.key_missing",
                "还没有连接文档识别服务。".into(),
                action("open_settings", "去连接"),
                Some(action("use_demo", "先用示例题体验")),
            )
        } else if lower.contains("llm api key") {
            (
                "llm.key_missing",
                "还没有连接 AI 模型。".into(),
                action("open_settings", "去连接"),
                Some(action("use_demo", "先用示例题体验")),
            )
        } else if lower.contains("embedding api key") {
            (
                "embed.key_missing",
                "智能搜题还没有连接，先用关键词搜索。".into(),
                action("open_settings", "去连接"),
                None,
            )
        } else if lower.contains("connection refused")
            || lower.contains("error sending request")
            || lower.contains("dns error")
        {
            let (name, hint) = local_service(&lower, service_hint);
            (
                "service.connect_refused",
                format!("{name}没有运行。{hint}"),
                action("recheck", "重新检测"),
                Some(action("open_settings", "打开设置")),
            )
        } else if lower.contains("timed out") || lower.contains("timeout") {
            (
                "service.timeout",
                "网络较慢，服务在限定时间内没有回应。".into(),
                action("retry", "重试"),
                Some(action("wait_more", "继续等待")),
            )
        } else if lower.contains("http 401") || lower.contains("http 403") {
            (
                "service.key_rejected",
                "服务的密钥不正确或已过期。".into(),
                action("update_key", "更新密钥"),
                None,
            )
        } else if lower.contains("http 404") {
            (
                "service.not_found",
                "服务地址不对，请检查高级选项里的地址。".into(),
                action("open_settings", "打开高级选项"),
                None,
            )
        } else if lower.contains("http 429") {
            (
                "service.rate_limited",
                "请求太频繁，请稍后重试。".into(),
                action("retry", "重试"),
                None,
            )
        } else if lower.contains("http 5") {
            (
                "service.server_error",
                "服务暂时出错，请稍后重试。".into(),
                action("retry", "重试"),
                None,
            )
        } else if lower.contains("not valid") && lower.contains("json") || lower.contains("no structured") {
            (
                "llm.bad_output",
                "AI 没能把这份文件拆成题目。换一个更强的模型通常能解决。".into(),
                action("retry", "重试"),
                Some(action("open_settings", "更换模型")),
            )
        } else if lower.contains("no questions") {
            (
                "split.no_questions",
                "这份文件里没有找到题目，是不是选错了文件？".into(),
                action("choose_file", "换个文件"),
                None,
            )
        } else if lower.contains("still running") || lower.contains("five minutes") {
            (
                "mineru.timeout",
                "识别服务排队较久。".into(),
                action("wait_more", "继续等待"),
                Some(action("retry", "稍后重试")),
            )
        } else if lower.contains("could not parse") {
            (
                "mineru.parse_failed",
                "这份文件没能识别，可能是扫描件太模糊或文件已加密。".into(),
                action("choose_file", "换个文件"),
                Some(action("retry", "重试")),
            )
        } else if lower.contains("no approved questions match") || lower.contains("did not pick") {
            (
                "compose.no_candidates",
                "题库里符合要求的题不够。放宽单元或难度再试试。".into(),
                action("loosen_request", "放宽要求"),
                None,
            )
        } else if lower.contains("qa found") {
            (
                "compose.qa_failed",
                "排版前检查发现问题，已标出相关题目。".into(),
                action("edit_question", "查看问题"),
                None,
            )
        } else if lower.contains("could not compile") {
            (
                "compile.failed",
                "试卷排版没有成功。出错的题目已标出，可以修改后再生成预览。".into(),
                action("retry", "重试"),
                None,
            )
        } else if lower.contains("tectonic is not available")
            || lower.contains("no tex engine")
            || lower.contains("tex engine")
        {
            (
                "compile.engine",
                "高精度排版组件不可用，请重新安装 APForge。".into(),
                action("retry", "重试"),
                None,
            )
        } else {
            (
                "task.failed",
                "这一步没有完成。可以重试，或拷贝诊断信息反馈。".into(),
                action("retry", "重试"),
                Some(action("copy_diagnostics", "拷贝诊断信息")),
            )
        };
    RecoverableError {
        code: code.to_string(),
        friendly_message: message,
        suggested_action: primary,
        secondary_action: secondary,
    }
}

fn local_service(lower: &str, hint: Option<&str>) -> (&'static str, &'static str) {
    if hint == Some("lmstudio")
        || lower.contains(":1234")
        || lower.contains("chat/completions")
        || lower.contains("/v1/models")
        || lower.contains("/v1/embeddings")
        || lower.contains("lm studio")
    {
        ("LM Studio ", "打开 LM Studio 并加载模型后再试。")
    } else if lower.contains(":11434") || hint == Some("ollama") || lower.contains("ollama") {
        ("Ollama ", "打开 Ollama 应用后再试。")
    } else if hint == Some("embedding")
        || lower.contains("embedding")
        || lower.contains("embeddings")
    {
        ("智能搜题服务", "请确认智能搜题服务已启动、地址正确。")
    } else if hint == Some("mineru")
        || lower.contains("file-urls")
        || lower.contains("extract-results")
        || lower.contains("mineru")
        || lower.contains("/api/v4/")
    {
        ("文档识别服务", "请确认识别服务已启动、地址正确。")
    } else if lower.contains("127.0.0.1") || lower.contains("localhost") {
        ("本机服务", "请确认本机服务已启动、地址正确。")
    } else {
        ("联网服务", "请确认服务已启动、地址正确。")
    }
}
