import type { FileFormat } from "../types/conversion";

/** Human-readable byte size, e.g. "2.4 MB". */
export function formatBytes(bytes: number): string {
  if (bytes === 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  const i = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1);
  const value = bytes / 1024 ** i;
  return `${value >= 100 || i === 0 ? value.toFixed(0) : value.toFixed(1)} ${units[i]}`;
}

/** Uppercase display label for a format id. */
export function formatLabel(format: FileFormat): string {
  return format.toUpperCase();
}
