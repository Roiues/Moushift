import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import type { ConversionResult, DetectedFile, FileFormat } from "../types/conversion";

/** Ask the Rust backend what a file is (extension + content signatures). */
export function inspectFile(path: string): Promise<DetectedFile> {
  return invoke("inspect_file", { path });
}

/** Query the ConversionRegistry for available target formats. */
export function availableFormats(format: FileFormat): Promise<FileFormat[]> {
  return invoke("available_formats", { format });
}

/** Run a single conversion on the backend. */
export function convertFile(
  inputPath: string,
  outputFormat: FileFormat,
): Promise<ConversionResult> {
  return invoke("convert_file", { request: { inputPath, outputFormat } });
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
