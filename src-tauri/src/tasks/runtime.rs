use super::errors::classify;
use super::event::*;
use crate::db::Library;
use crate::error::{AppError, AppResult};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const EVENT_NAME: &str = "task-progress";
const MIN_EMIT_GAP: Duration = Duration::from_millis(100);
const ACTIVITY_KEEP: usize = 20;

pub trait EventSink: Send + Sync {
    fn emit(&self, event: &TaskProgressEvent);
}

/// Collects events in memory. Used by tests and by the in-process runner.
#[derive(Default)]
pub struct VecSink {
    pub events: Mutex<Vec<TaskProgressEvent>>,
}

impl EventSink for VecSink {
    fn emit(&self, event: &TaskProgressEvent) {
        self.events.lock().unwrap().push(event.clone());
    }
}

pub struct TauriSink {
    pub app: tauri::AppHandle,
}

impl EventSink for TauriSink {
    fn emit(&self, event: &TaskProgressEvent) {
        use tauri::{Emitter, Manager};
        let _ = self.app.emit(EVENT_NAME, event);
        if let Some(window) = self.app.get_webview_window("main") {
            let (status, progress) = if event.status.is_terminal() {
                (tauri::window::ProgressBarStatus::None, None)
            } else {
                (
                    tauri::window::ProgressBarStatus::Normal,
                    Some(event.progress_pct.round().clamp(0.0, 100.0) as u64),
                )
            };
            let _ = window.set_progress_bar(tauri::window::ProgressBarState {
                status: Some(status),
                progress,
            });
            let background = !window.is_focused().unwrap_or(true);
            if background && matches!(event.status, TaskStatus::Completed | TaskStatus::Failed) {
                notify_background(&event.live_message);
            }
        }
    }
}

fn notify_background(body: &str) {
    #[cfg(target_os = "macos")]
    {
        let safe: String = body.chars().filter(|c| *c != '"' && *c != '\\').collect();
        let _ = std::process::Command::new("osascript")
            .arg("-e")
            .arg(format!(
                "display notification \"{safe}\" with title \"APForge\""
            ))
            .spawn();
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = body;
    }
}

#[derive(Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// Deletes recorded paths unless disarmed. Used so a cancelled or failed task
/// leaves no partial files behind.
pub struct CleanupGuard {
    paths: Vec<PathBuf>,
    armed: bool,
}

impl CleanupGuard {
    pub fn new() -> Self {
        Self {
            paths: Vec::new(),
            armed: true,
        }
    }
    pub fn track(&mut self, path: PathBuf) {
        self.paths.push(path);
    }
    pub fn disarm(&mut self) {
        self.armed = false;
    }
    pub fn clean_now(&mut self) {
        for path in self.paths.drain(..) {
            if path.is_dir() {
                let _ = std::fs::remove_dir_all(&path);
            } else {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
}

impl Drop for CleanupGuard {
    fn drop(&mut self) {
        if self.armed {
            self.clean_now();
        }
    }
}

struct TaskEntry {
    cancel: CancelToken,
    wait_more: Arc<AtomicBool>,
    latest: Option<TaskProgressEvent>,
    activity: Vec<String>,
    last_emit: Option<Instant>,
    last_pct: f32,
}

pub struct TaskRegistry {
    inner: Mutex<HashMap<String, TaskEntry>>,
    sink: Mutex<Arc<dyn EventSink>>,
}

impl TaskRegistry {
    pub fn new(sink: Arc<dyn EventSink>) -> Self {
        Self {
            inner: Mutex::new(HashMap::new()),
            sink: Mutex::new(sink),
        }
    }

    pub fn set_sink(&self, sink: Arc<dyn EventSink>) {
        *self.sink.lock().unwrap() = sink;
    }

    pub fn register(&self, task_id: &str) -> CancelToken {
        let token = CancelToken::default();
        self.inner.lock().unwrap().insert(
            task_id.to_string(),
            TaskEntry {
                cancel: token.clone(),
                wait_more: Arc::new(AtomicBool::new(false)),
                latest: None,
                activity: Vec::new(),
                last_emit: None,
                last_pct: 0.0,
            },
        );
        token
    }

    /// Registers a task with an initial `Pending` snapshot so `list_tasks` and
    /// `waitForTask` can observe it immediately before the worker thread starts.
    pub fn register_pending(&self, task_id: &str, task_type: TaskType, total_stages: u8) -> CancelToken {
        let token = self.register(task_id);
        let initial = TaskProgressEvent {
            task_id: task_id.to_string(),
            task_type,
            seq: 0,
            stage_id: "pending".into(),
            stage_label: "准备开始".into(),
            stage_index: 0,
            total_stages,
            status: TaskStatus::Pending,
            progress_pct: 0.0,
            current_item: None,
            total_items: None,
            item_unit: None,
            attempt: None,
            max_attempts: None,
            heartbeat: false,
            live_message: "正在准备任务…".into(),
            technical_detail: None,
            elapsed_ms: 0,
            recoverable_error: None,
            summary: None,
        };
        if let Ok(mut map) = self.inner.lock() {
            if let Some(entry) = map.get_mut(task_id) {
                entry.latest = Some(initial);
            }
        }
        token
    }

    /// Emits a terminal `Failed` event if a worker panicked or exited without
    /// publishing a terminal state, preventing UI waiters from hanging forever.
    pub fn ensure_terminal_on_exit(&self, task_id: &str, task_type: TaskType, detail: &str) {
        let should_fail = {
            let map = self.inner.lock().unwrap();
            map.get(task_id)
                .map(|entry| {
                    entry
                        .latest
                        .as_ref()
                        .map(|ev| !ev.status.is_terminal())
                        .unwrap_or(true)
                })
                .unwrap_or(false)
        };
        if !should_fail {
            return;
        }
        let (seq, stage_id, stage_label, stage_index, total_stages, pct) = {
            let map = self.inner.lock().unwrap();
            let entry = map.get(task_id);
            let prev = entry.and_then(|e| e.latest.as_ref());
            (
                prev.map(|e| e.seq + 1).unwrap_or(1),
                prev.map(|e| e.stage_id.clone())
                    .unwrap_or_else(|| "error".into()),
                prev.map(|e| e.stage_label.clone())
                    .unwrap_or_else(|| "任务异常中断".into()),
                prev.map(|e| e.stage_index).unwrap_or(0),
                prev.map(|e| e.total_stages).unwrap_or(1),
                entry.map(|e| e.last_pct).unwrap_or(0.0),
            )
        };
        let err = AppError::msg(detail);
        let recoverable = classify(&err, None);
        self.publish(TaskProgressEvent {
            task_id: task_id.to_string(),
            task_type,
            seq,
            stage_id,
            stage_label,
            stage_index,
            total_stages,
            status: TaskStatus::Failed,
            progress_pct: pct,
            current_item: None,
            total_items: None,
            item_unit: None,
            attempt: None,
            max_attempts: None,
            heartbeat: false,
            live_message: recoverable.friendly_message.clone(),
            technical_detail: Some(detail.to_string()),
            elapsed_ms: 0,
            recoverable_error: Some(recoverable),
            summary: None,
        });
    }

    pub fn cancel_token(&self, task_id: &str) -> Option<CancelToken> {
        self.inner
            .lock()
            .unwrap()
            .get(task_id)
            .map(|entry| entry.cancel.clone())
    }

    pub fn request_wait_more(&self, task_id: &str) -> bool {
        let map = self.inner.lock().unwrap();
        if let Some(entry) = map.get(task_id) {
            entry.wait_more.store(true, Ordering::SeqCst);
            true
        } else {
            false
        }
    }

    pub fn take_wait_more(&self, task_id: &str) -> bool {
        let map = self.inner.lock().unwrap();
        map.get(task_id)
            .map(|entry| entry.wait_more.swap(false, Ordering::SeqCst))
            .unwrap_or(false)
    }

    pub fn cancel(&self, task_id: &str) -> bool {
        let map = self.inner.lock().unwrap();
        if let Some(entry) = map.get(task_id) {
            entry.cancel.cancel();
            true
        } else {
            false
        }
    }

    pub fn list(&self) -> Vec<TaskSnapshot> {
        let map = self.inner.lock().unwrap();
        let mut out: Vec<TaskSnapshot> = map
            .values()
            .filter_map(|entry| {
                entry.latest.clone().map(|latest| TaskSnapshot {
                    latest,
                    activity: entry.activity.clone(),
                    cancel_requested: entry.cancel.is_cancelled(),
                })
            })
            .collect();
        out.sort_by(|a, b| a.latest.task_id.cmp(&b.latest.task_id));
        out
    }

    /// Records and emits one event. Progress never goes backwards. Non-terminal
    /// events closer than 100 ms apart are coalesced, except stage, status and
    /// heartbeat changes, which always go out.
    pub fn publish(&self, mut event: TaskProgressEvent) {
        let mut map = self.inner.lock().unwrap();
        let Some(entry) = map.get_mut(&event.task_id) else {
            return;
        };
        if event.progress_pct < entry.last_pct {
            event.progress_pct = entry.last_pct;
        }
        entry.last_pct = event.progress_pct;
        let stage_changed = entry
            .latest
            .as_ref()
            .map(|prev| prev.stage_id != event.stage_id || prev.status != event.status)
            .unwrap_or(true);
        let force = stage_changed || event.status.is_terminal() || event.heartbeat;
        let now = Instant::now();
        let too_soon = entry
            .last_emit
            .map(|t| now.duration_since(t) < MIN_EMIT_GAP)
            .unwrap_or(false);
        if !force && too_soon {
            entry.latest = Some(event);
            return;
        }
        entry.last_emit = Some(now);
        if !event.live_message.is_empty()
            && entry.activity.last().map(|s| s.as_str()) != Some(event.live_message.as_str())
        {
            entry.activity.push(event.live_message.clone());
            if entry.activity.len() > ACTIVITY_KEEP {
                let drop = entry.activity.len() - ACTIVITY_KEEP;
                entry.activity.drain(0..drop);
            }
        }
        entry.latest = Some(event.clone());
        drop(map);
        let sink = self.sink.lock().unwrap().clone();
        sink.emit(&event);
    }
}

/// Per-task context handed to every stage function.
pub struct TaskContext {
    pub id: String,
    pub task_type: TaskType,
    pub cancel: CancelToken,
    pub cleanup: CleanupGuard,
    pub registry: Arc<TaskRegistry>,
    started: Instant,
    seq: u64,
    stage_index: u8,
    total_stages: u8,
    stage_id: String,
    stage_label: String,
    stage_start_pct: f32,
    stage_weight: f32,
}

impl TaskContext {
    pub fn new(
        id: String,
        task_type: TaskType,
        total_stages: u8,
        cancel: CancelToken,
        registry: Arc<TaskRegistry>,
    ) -> Self {
        Self {
            id,
            task_type,
            cancel,
            cleanup: CleanupGuard::new(),
            registry,
            started: Instant::now(),
            seq: 0,
            stage_index: 0,
            total_stages,
            stage_id: String::new(),
            stage_label: String::new(),
            stage_start_pct: 0.0,
            stage_weight: 0.0,
        }
    }

    pub fn checkpoint(&self) -> AppResult<()> {
        if self.cancel.is_cancelled() {
            Err(AppError::Cancelled)
        } else {
            Ok(())
        }
    }

    /// Sleep in short slices so cancel is noticed quickly.
    pub fn sleep_cancellable(&self, total: Duration) -> AppResult<()> {
        let step = Duration::from_millis(250);
        let mut left = total;
        while left > Duration::ZERO {
            self.checkpoint()?;
            let slice = left.min(step);
            std::thread::sleep(slice);
            left = left.saturating_sub(slice);
        }
        self.checkpoint()
    }

    pub fn begin_stage(
        &mut self,
        index: u8,
        stage_id: &str,
        stage_label: &str,
        start_pct: f32,
        weight: f32,
        message: &str,
    ) {
        self.stage_index = index;
        self.stage_id = stage_id.to_string();
        self.stage_label = stage_label.to_string();
        self.stage_start_pct = start_pct;
        self.stage_weight = weight;
        self.emit(TaskStatus::Running, start_pct, None, None, None, message, None, false, None);
    }

    pub fn progress_items(
        &mut self,
        current: u32,
        total: u32,
        unit: &str,
        message: &str,
    ) {
        let frac = if total == 0 {
            0.0
        } else {
            (current as f32 / total as f32).clamp(0.0, 1.0)
        };
        let pct = self.stage_start_pct + self.stage_weight * frac;
        self.emit(
            TaskStatus::Running,
            pct,
            Some(current),
            Some(total),
            Some(unit.to_string()),
            message,
            None,
            false,
            None,
        );
    }

    pub fn heartbeat(&mut self, message: &str) {
        let pct = self
            .registry
            .inner
            .lock()
            .unwrap()
            .get(&self.id)
            .map(|e| e.last_pct)
            .unwrap_or(self.stage_start_pct);
        self.emit(
            TaskStatus::Running,
            pct,
            None,
            None,
            None,
            message,
            None,
            true,
            None,
        );
    }

    pub fn retrying(&mut self, attempt: u8, max_attempts: u8, message: &str) {
        let pct = self
            .registry
            .inner
            .lock()
            .unwrap()
            .get(&self.id)
            .map(|e| e.last_pct)
            .unwrap_or(self.stage_start_pct);
        self.seq += 1;
        let event = TaskProgressEvent {
            task_id: self.id.clone(),
            task_type: self.task_type,
            seq: self.seq,
            stage_id: self.stage_id.clone(),
            stage_label: self.stage_label.clone(),
            stage_index: self.stage_index,
            total_stages: self.total_stages,
            status: TaskStatus::Retrying,
            progress_pct: pct,
            current_item: None,
            total_items: None,
            item_unit: None,
            attempt: Some(attempt),
            max_attempts: Some(max_attempts),
            heartbeat: false,
            live_message: message.to_string(),
            technical_detail: None,
            elapsed_ms: self.started.elapsed().as_millis() as u64,
            recoverable_error: None,
            summary: None,
        };
        self.registry.publish(event);
    }

    pub fn complete(&mut self, message: &str, summary: TaskSummary) {
        self.emit(
            TaskStatus::Completed,
            100.0,
            None,
            None,
            None,
            message,
            None,
            false,
            Some(summary),
        );
        self.cleanup.disarm();
    }

    /// Shows a recoverable failure without cleaning partial files, so the
    /// same task can resume after the teacher chooses 继续等待.
    pub fn pause_for_action(&mut self, err: &AppError, service_hint: Option<&str>) {
        let recoverable = classify(err, service_hint);
        let pct = self
            .registry
            .inner
            .lock()
            .unwrap()
            .get(&self.id)
            .map(|e| e.last_pct)
            .unwrap_or(0.0);
        self.seq += 1;
        let event = TaskProgressEvent {
            task_id: self.id.clone(),
            task_type: self.task_type,
            seq: self.seq,
            stage_id: self.stage_id.clone(),
            stage_label: self.stage_label.clone(),
            stage_index: self.stage_index,
            total_stages: self.total_stages,
            status: TaskStatus::Failed,
            progress_pct: pct,
            current_item: None,
            total_items: None,
            item_unit: None,
            attempt: None,
            max_attempts: None,
            heartbeat: false,
            live_message: recoverable.friendly_message.clone(),
            technical_detail: Some(err.to_string()),
            elapsed_ms: self.started.elapsed().as_millis() as u64,
            recoverable_error: Some(recoverable),
            summary: None,
        };
        self.registry.publish(event);
    }

    pub fn fail(&mut self, err: &AppError, service_hint: Option<&str>) {
        let recoverable = classify(err, service_hint);
        let pct = self
            .registry
            .inner
            .lock()
            .unwrap()
            .get(&self.id)
            .map(|e| e.last_pct)
            .unwrap_or(0.0);
        self.seq += 1;
        let event = TaskProgressEvent {
            task_id: self.id.clone(),
            task_type: self.task_type,
            seq: self.seq,
            stage_id: self.stage_id.clone(),
            stage_label: self.stage_label.clone(),
            stage_index: self.stage_index,
            total_stages: self.total_stages,
            status: TaskStatus::Failed,
            progress_pct: pct,
            current_item: None,
            total_items: None,
            item_unit: None,
            attempt: None,
            max_attempts: None,
            heartbeat: false,
            live_message: recoverable.friendly_message.clone(),
            technical_detail: Some(err.to_string()),
            elapsed_ms: self.started.elapsed().as_millis() as u64,
            recoverable_error: Some(recoverable),
            summary: None,
        };
        self.registry.publish(event);
        self.cleanup.clean_now();
        self.cleanup.disarm();
    }

    pub fn cancelled(&mut self, message: &str) {
        let pct = self
            .registry
            .inner
            .lock()
            .unwrap()
            .get(&self.id)
            .map(|e| e.last_pct)
            .unwrap_or(0.0);
        self.emit(
            TaskStatus::Cancelled,
            pct,
            None,
            None,
            None,
            message,
            None,
            false,
            None,
        );
        self.cleanup.clean_now();
        self.cleanup.disarm();
    }

    fn emit(
        &mut self,
        status: TaskStatus,
        pct: f32,
        current: Option<u32>,
        total: Option<u32>,
        unit: Option<String>,
        message: &str,
        detail: Option<String>,
        heartbeat: bool,
        summary: Option<TaskSummary>,
    ) {
        self.seq += 1;
        let event = TaskProgressEvent {
            task_id: self.id.clone(),
            task_type: self.task_type,
            seq: self.seq,
            stage_id: self.stage_id.clone(),
            stage_label: self.stage_label.clone(),
            stage_index: self.stage_index,
            total_stages: self.total_stages,
            status,
            progress_pct: pct.clamp(0.0, 100.0),
            current_item: current,
            total_items: total,
            item_unit: unit,
            attempt: None,
            max_attempts: None,
            heartbeat,
            live_message: message.to_string(),
            technical_detail: detail,
            elapsed_ms: self.started.elapsed().as_millis() as u64,
            recoverable_error: None,
            summary,
        };
        self.registry.publish(event);
    }
}

/// Opens a second SQLite connection for a background task so the UI connection
/// is not held for the whole job.
pub fn open_task_library(root: &std::path::Path) -> AppResult<Library> {
    Library::open(root)
}

pub fn new_task_id(prefix: &str) -> String {
    format!("{prefix}_{}", uuid::Uuid::new_v4().simple())
}
