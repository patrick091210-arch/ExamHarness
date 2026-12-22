export type TaskType = "import_parse" | "index_embed" | "exam_compose" | "pdf_export";

export type TaskStatus =
  | "pending"
  | "running"
  | "retrying"
  | "completed"
  | "failed"
  | "cancelled";

export type SuggestedActionId =
  | "retry"
  | "recheck"
  | "open_settings"
  | "update_key"
  | "use_demo"
  | "choose_file"
  | "wait_more"
  | "loosen_request"
  | "edit_question"
  | "replace_question"
  | "rebuild_index"
  | "reveal_in_finder"
  | "open_file"
  | "start_review"
  | "approve_clean"
  | "export_student"
  | "export_teacher"
  | "copy_diagnostics"
  | "view_change";

export interface SuggestedAction {
  id: SuggestedActionId | string;
  label: string;
  payload?: Record<string, unknown>;
}

export interface RecoverableError {
  code: string;
  friendlyMessage: string;
  suggestedAction: SuggestedAction;
  secondaryAction?: SuggestedAction;
}

export interface TaskSummary {
  headline: string;
  stats: { label: string; value: string; tone?: "ok" | "review" | "error" }[];
  nextActions: SuggestedAction[];
}

export interface TaskProgressEvent {
  taskId: string;
  taskType: TaskType;
  seq: number;
  stageId: string;
  stageLabel: string;
  stageIndex: number;
  totalStages: number;
  status: TaskStatus;
  progressPct: number;
  currentItem?: number;
  totalItems?: number;
  itemUnit?: string;
  attempt?: number;
  maxAttempts?: number;
  heartbeat?: boolean;
  liveMessage: string;
  technicalDetail?: string;
  elapsedMs: number;
  recoverableError?: RecoverableError;
  summary?: TaskSummary;
}

export interface TaskHandle {
  taskId: string;
  taskType: TaskType;
}

export interface TaskSnapshot {
  latest: TaskProgressEvent;
  activity: string[];
  cancelRequested: boolean;
}

export const TERMINAL: TaskStatus[] = ["completed", "failed", "cancelled"];
