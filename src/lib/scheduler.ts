import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { FileFormat, PdfQuality } from "../types/conversion";

// ---------------------------------------------------------------------------
// Types matching the Rust backend (serde camelCase)
// ---------------------------------------------------------------------------

export type SchedulerTaskStatus =
  | "pending"
  | "queued"
  | "running"
  | "success"
  | "failed"
  | "cancelled"
  // Backward compat: v0.2 used "converting" before "running" was introduced.
  | "converting";

export interface ConversionTask {
  id: string;
  inputPath: string;
  inputName: string;
  inputFormat: FileFormat;
  outputFormat: FileFormat;
  outputPath: string | null;
  outputPaths: string[];
  status: SchedulerTaskStatus;
  progress: number;
  error: string | null;
  createdAt: number;
  startedAt: number | null;
  finishedAt: number | null;
  pageRange: string | null;
  quality: PdfQuality | null;
  outputDirectory: string | null;
  outputSizeBytes: number | null;
  durationMs: number | null;
}

export type ProgressEvent =
  | { kind: "determinate"; ratio: number; detail?: string }
  | { kind: "indeterminate"; stage?: string };

export interface ProgressNotification {
  taskId: string;
  event: ProgressEvent;
  timestampMs: number;
}

export interface SubmitConversionRequest {
  inputPath: string;
  outputFormat: FileFormat;
  pageRange?: string;
  quality?: PdfQuality;
  /**
   * Optional custom output directory. When omitted the converter writes
   * next to the input file (the existing behaviour).
   *
   * NOTE: currently a UI-side hint only — the Rust converter writes next
   * to the input file regardless. Wire-up into `OutputManager` is a
   * follow-up task; this field exists so the UI contract is stable.
   */
  outputDirectory?: string;
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

/** Submit a conversion to the queue scheduler. Returns the task id. */
export function submitConversion(
  request: SubmitConversionRequest,
): Promise<string> {
  return invoke("submit_conversion", { request });
}

/** Ask the scheduler to cancel a task. Ok = accepted, not yet Cancelled. */
export function cancelConversion(taskId: string): Promise<void> {
  return invoke("cancel_conversion", { taskId });
}

/** Snapshot of a single task. */
export function getConversionTask(
  taskId: string,
): Promise<ConversionTask | null> {
  return invoke("get_conversion_task", { taskId });
}

/** Snapshot of all tasks the manager is currently holding. */
export function getAllConversionTasks(): Promise<ConversionTask[]> {
  return invoke("get_all_conversion_tasks");
}

/** Snapshot of persisted terminal history from the SQLite store. */
export function getConversionHistory(
  limit?: number,
): Promise<ConversionTask[]> {
  return invoke("get_conversion_history", { limit });
}

/** Application settings stored in the backend JSON config. */
export interface AppSettings {
  language: string;
  theme: string;
  defaultOutputDirectory: string | null;
  defaultFormat: string | null;
  defaultQuality: number | null;
  maxConcurrentTasks: number;
  historyLimit: number;
  maxHistoryEntries: number;
}

/** Fetch the current application settings. */
export function getSettings(): Promise<AppSettings> {
  return invoke("get_settings");
}

/** Persist new application settings. */
export function saveSettings(settings: AppSettings): Promise<void> {
  return invoke("save_settings", { newSettings: settings });
}

/** Delete all persisted conversion history. */
export function clearConversionHistory(): Promise<void> {
  return invoke("clear_conversion_history");
}

/** Subscribe to the backend's progress broadcast. */
export function onConversionProgress(
  handler: (n: ProgressNotification) => void,
): Promise<UnlistenFn> {
  return listen<ProgressNotification>("conversion-progress", (e) =>
    handler(e.payload),
  );
}

// ---------------------------------------------------------------------------
// System commands
// ---------------------------------------------------------------------------

/** Open a file with the OS default handler. */
export function openFile(path: string): Promise<void> {
  return invoke("open_file", { path });
}

/** Reveal a file in the OS file manager with the file selected. */
export function revealInFolder(path: string): Promise<void> {
  return invoke("reveal_in_folder", { path });
}

// ---------------------------------------------------------------------------
// Dialog commands
// ---------------------------------------------------------------------------

/**
 * Open a native directory picker and return the selected path, or `null`
 * if the user cancelled.
 */
export function chooseOutputDirectory(): Promise<string | null> {
  return invoke("choose_output_directory");
}
