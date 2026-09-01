export type FileFormat = "png" | "jpg" | "jpeg" | "webp" | "bmp" | "pdf";

export type PdfQuality = "standard" | "high";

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
  pageCount?: number | null;
}

export interface ConversionResult {
  taskId: string;
  inputPath: string;
  outputPath: string;
  outputFormat: FileFormat;
  sizeBytes: number;
  durationMs: number;
  outputPaths?: string[];
}

export interface PdfToolResult {
  outputPath: string;
  sizeBytes: number;
  durationMs: number;
  outputPaths?: string[];
}

export type TaskStatus = "idle" | "converting" | "success" | "failed";

export interface AppErrorInfo {
  code: string;
  message: string;
}
