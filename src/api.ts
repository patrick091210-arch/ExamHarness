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
