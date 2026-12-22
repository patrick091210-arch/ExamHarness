import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import type {
  AppSettings,
  BankSearchQuery,
  EmbeddingModelInfo,
  ImportProgress,
  ImportQueue,
  QuestionEdit,
  QuestionRecord,
  ReviewItem,
  SearchHit,
  Subject,
  ComposeRequest,
  CompileOutcome,
  ExamBlueprint,
  ExamRecord,
  ExportOutcome,
  HistoryRow,
  QaReport,
  OnboardingState,
  EngineAvailability,
} from "./types";

export function inTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function pickImportFile(): Promise<string | null> {
  if (!inTauri()) {
    return "mock://calc-bc-sample.pdf";
  }
  const selected = await open({
    multiple: false,
    filters: [
      { name: "Sources", extensions: ["pdf", "tex", "png", "jpg", "jpeg", "csv"] },
    ],
  });
  return typeof selected === "string" ? selected : null;
}

export async function importFile(path: string): Promise<number> {
  return invoke("import_file", { path });
}

export type DeletePreview = { question_ids: number[]; exams: { exam_id: number; title: string }[] };
export type DeleteUndo = {
  question_ids: number[];
  previous_status: [number, string][];
  import_id: number | null;
  import_status: string | null;
};

export async function previewDeleteQuestion(questionId: number): Promise<DeletePreview> {
  return invoke("preview_delete_question", { questionId });
}
export async function deleteQuestion(questionId: number, force: boolean): Promise<DeleteUndo> {
  return invoke("delete_question", { questionId, force });
}
export async function previewDeleteImport(importId: number): Promise<DeletePreview> {
  return invoke("preview_delete_import", { importId });
}
export async function deleteImport(importId: number, force: boolean): Promise<DeleteUndo> {
  return invoke("delete_import", { importId, force });
}
export async function restoreDeleted(undo: DeleteUndo): Promise<void> {
  return invoke("restore_deleted", { undo });
}

export async function startCompose(request: unknown): Promise<{ taskId: string }> {
  return invoke("start_compose", { request });
}
export async function startExport(examId: number, destDir: string | null): Promise<{ taskId: string }> {
  return invoke("start_export", { examId, destDir });
}
export async function startCompile(examId: number): Promise<{ taskId: string }> {
  return invoke("start_compile", { examId });
}
export async function continueWait(taskId: string): Promise<boolean> {
  return invoke("continue_wait", { taskId });
}

export async function startImport(
  path: string,
  force = false,
): Promise<{ taskId: string; taskType: string }> {
  return invoke("start_import", { path, force });
}

export async function approveCleanQuestions(importId: number): Promise<number> {
  return invoke("approve_clean_questions", { importId });
}

export async function importSourceDataUrl(importId: number): Promise<string | null> {
  return invoke("import_source_data_url", { importId });
}

/** Resolves when the task reaches a terminal status. Polls the snapshot; the
 *  progress panel in the next change listens to events instead. */
export async function waitForTask(taskId: string): Promise<void> {
  for (;;) {
    const snaps = await invoke<{ latest: { taskId: string; status: string; liveMessage: string; recoverableError?: { friendlyMessage: string; suggestedAction?: { id: string } } } }[]>(
      "list_tasks",
    );
    const snap = snaps.find((s) => s.latest.taskId === taskId);
    if (snap && ["completed", "failed", "cancelled"].includes(snap.latest.status)) {
      const waiting =
        snap.latest.status === "failed" &&
        snap.latest.recoverableError?.suggestedAction?.id === "wait_more";
      if (waiting) {
        await new Promise((resolve) => window.setTimeout(resolve, 200));
        continue;
      }
      if (snap.latest.status === "failed") {
        throw new Error(snap.latest.recoverableError?.friendlyMessage || snap.latest.liveMessage);
      }
      if (snap.latest.status === "cancelled") {
        throw new Error(snap.latest.liveMessage);
      }
      return;
    }
    await new Promise((resolve) => window.setTimeout(resolve, 200));
  }
}

export async function getReviewQueue(): Promise<ImportQueue[]> {
  return invoke("get_review_queue");
}

export async function saveQuestion(edit: QuestionEdit): Promise<ReviewItem> {
  return invoke("save_question", { edit });
}

export async function approveQuestion(questionId: number): Promise<ReviewItem> {
  return invoke("approve_review_question", { questionId });
}

export async function listApproved(): Promise<QuestionRecord[]> {
  return invoke("list_approved");
}

export async function searchBank(query: BankSearchQuery): Promise<SearchHit[]> {
  return invoke("search_bank", { query });
}

export async function similarQuestions(questionId: number): Promise<SearchHit[]> {
  return invoke("similar_questions", { questionId });
}

export async function embedApprovedQuestions(): Promise<number> {
  return invoke("embed_approved_questions");
}

export async function bankUnits(): Promise<string[]> {
  return invoke("bank_units");
}

export async function embeddingModels(): Promise<EmbeddingModelInfo[]> {
  return invoke("embedding_models");
}

export async function getSubjects(): Promise<Subject[]> {
  return invoke("get_subjects");
}

export async function getSettings(): Promise<AppSettings> {
  return invoke("get_settings");
}

export async function saveSettings(settings: AppSettings): Promise<AppSettings> {
  return invoke("save_settings", { settings });
}

export async function setSecret(name: string, secret: string): Promise<AppSettings> {
  return invoke("set_secret", { name, secret });
}

export async function removeSecret(name: string): Promise<AppSettings> {
  return invoke("remove_secret", { name });
}

export async function openSettingsWindow(): Promise<void> {
  if (!inTauri()) {
    window.open("?window=settings", "settings");
    return;
  }
  return invoke("open_settings_window");
}

export async function libraryPath(): Promise<string> {
  return invoke("library_path");
}

export async function getUiState(): Promise<{ workspace: string; examId: number | null }> {
  if (!inTauri()) return { workspace: "import", examId: null };
  return invoke("get_ui_state");
}

export async function saveUiState(workspace: string, examId: number | null): Promise<void> {
  if (!inTauri()) return;
  return invoke("save_ui_state", { workspace, examId });
}

export async function revealLibrary(): Promise<void> {
  if (!inTauri()) return;
  const path = await libraryPath();
  const { revealItemInDir } = await import("@tauri-apps/plugin-opener");
  await revealItemInDir(path);
}

export async function onImportProgress(
  handler: (progress: ImportProgress) => void,
): Promise<() => void> {
  if (!inTauri()) return () => undefined;
  const unlisten = await listen<ImportProgress>("import-progress", (event) => {
    handler(event.payload);
  });
  return unlisten;
}

export async function onMenu(handler: (id: string) => void): Promise<() => void> {
  if (!inTauri()) return () => undefined;
  const unlisten = await listen<string>("menu", (event) => handler(event.payload));
  return unlisten;
}

export async function parseExamRequest(
  requestText: string,
  blueprint: ExamBlueprint | null,
): Promise<ExamBlueprint> {
  return invoke("parse_exam_request", { requestText, blueprint });
}

export async function composeExam(request: ComposeRequest): Promise<ExamRecord> {
  return invoke("compose_exam", { request });
}

export async function newExam(title: string): Promise<ExamRecord> {
  return invoke("new_exam", { title });
}

export async function getExam(examId: number): Promise<ExamRecord> {
  return invoke("get_exam", { examId });
}

export async function listExams(): Promise<ExamRecord[]> {
  return invoke("list_exams");
}

export async function reorderExamItems(examId: number, questionIds: number[]): Promise<ExamRecord> {
  return invoke("reorder_exam_items", { request: { exam_id: examId, question_ids: questionIds } });
}

export async function replaceExamItem(
  examId: number,
  questionId: number,
  harder: boolean,
): Promise<ExamRecord> {
  return invoke("replace_exam_item", {
    request: { exam_id: examId, question_id: questionId, harder },
  });
}

export async function addExamItem(examId: number, questionId: number): Promise<ExamRecord> {
  return invoke("add_exam_item", { request: { exam_id: examId, question_id: questionId } });
}

export async function removeExamItem(examId: number, questionId: number): Promise<ExamRecord> {
  return invoke("remove_exam_item", { request: { exam_id: examId, question_id: questionId } });
}

export async function qaExam(examId: number): Promise<QaReport> {
  return invoke("qa_exam", { examId });
}

export async function compileExam(examId: number): Promise<CompileOutcome> {
  return invoke("compile_exam", { examId });
}
export async function compileOutcome(examId: number): Promise<CompileOutcome> {
  return invoke("compile_outcome", { examId });
}

export async function exportExam(examId: number): Promise<ExportOutcome> {
  return invoke("export_exam", { examId });
}

export async function examPdfDataUrl(examId: number, variant: string): Promise<string | null> {
  return invoke("exam_pdf_data_url", { examId, variant });
}

export async function examHistory(): Promise<HistoryRow[]> {
  return invoke("exam_history");
}

export async function loadMockBank(): Promise<number> {
  return invoke("load_mock_bank");
}

export async function getOnboarding(): Promise<OnboardingState> {
  return invoke("get_onboarding");
}

export async function completeOnboarding(
  useMock: boolean,
  template: string,
): Promise<OnboardingState> {
  return invoke("complete_onboarding", { useMock, template });
}

export async function checkApiConnectivity(): Promise<OnboardingState> {
  return invoke("check_api_connectivity");
}

export async function engineAvailability(): Promise<EngineAvailability> {
  return invoke("engine_availability");
}
