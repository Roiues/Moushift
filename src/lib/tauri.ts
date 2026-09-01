import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import type {
  ConversionResult,
  DetectedFile,
  FileFormat,
  PdfQuality,
  PdfToolResult,
} from "../types/conversion";

/** Ask the Rust backend what a file is (extension + content signatures). */
export function inspectFile(path: string): Promise<DetectedFile> {
  return invoke("inspect_file", { path });
}

/** Query the ConversionRegistry for available target formats. */
export function availableFormats(format: FileFormat): Promise<FileFormat[]> {
  return invoke("available_formats", { format });
}

export interface ConvertOptions {
  /** PDF only: page range spec (e.g. "1-3,5"); empty = all pages. */
  pageRange?: string;
  /** PDF only: render quality. */
  quality?: PdfQuality;
}

/** Run a single conversion on the backend. */
export function convertFile(
  inputPath: string,
  outputFormat: FileFormat,
  options?: ConvertOptions,
): Promise<ConversionResult> {
  return invoke("convert_file", {
    request: {
      inputPath,
      outputFormat,
      pageRange: options?.pageRange?.trim() ? options.pageRange : undefined,
      quality: options?.quality,
    },
  });
}

/** Open the native file picker (single file). */
export async function pickFile(): Promise<string | null> {
  const selected = await open({
    multiple: false,
    directory: false,
    title: "Choose a file",
    filters: [{ name: "All files", extensions: ["*"] }],
  });
  return typeof selected === "string" ? selected : null;
}

/** Open the native file picker (multiple files). */
export async function pickFiles(): Promise<string[]> {
  const selected = await open({
    multiple: true,
    directory: false,
    title: "Choose files",
    filters: [{ name: "All files", extensions: ["*"] }],
  });
  if (Array.isArray(selected)) return selected;
  if (typeof selected === "string") return [selected];
  return [];
}

// ---------------------------------------------------------------------------
// PDF Tools
// ---------------------------------------------------------------------------

/** Create a single PDF from one or more images (one page per image). */
export function createPdfFromImages(paths: string[]): Promise<PdfToolResult> {
  return invoke("create_pdf_from_images", { paths });
}

/** Merge PDFs in the given order into merged.pdf. */
export function mergePdfs(paths: string[]): Promise<PdfToolResult> {
  return invoke("merge_pdfs", { paths });
}

/** Split a PDF: mode "every-page" or "range" (with a range spec). */
export function splitPdf(
  path: string,
  mode: "every-page" | "range",
  range?: string,
): Promise<PdfToolResult> {
  return invoke("split_pdf", { path, mode, range });
}

/** Extract pages (in the user's specified order) into a new PDF. */
export function extractPages(path: string, pages: string): Promise<PdfToolResult> {
  return invoke("extract_pages", { path, pages });
}

/** Rotate pages by 90/180/270; target is "all" or a range spec. */
export function rotatePdf(
  path: string,
  angle: number,
  target: string,
): Promise<PdfToolResult> {
  return invoke("rotate_pdf", { path, angle, target });
}
