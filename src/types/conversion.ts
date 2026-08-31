export type FileFormat = "png" | "jpg" | "jpeg" | "webp" | "bmp";

export type FileCategory =
  | "image"
  | "pdf"
  | "office"
  | "audio"
  | "video"
  | "archive"
  | "unknown";

export interface DetectedFile {
  path: string;
  name: string;
  extension: string;
  size: number;
  format: FileFormat | null;
  category: FileCategory;
  isSupported: boolean;
}

export interface ConversionResult {
  taskId: string;
  inputPath: string;
  outputPath: string;
  outputFormat: FileFormat;
  sizeBytes: number;
  durationMs: number;
}

export type TaskStatus = "idle" | "converting" | "success" | "failed";

export interface AppErrorInfo {
  code: string;
  message: string;
}
