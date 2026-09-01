import { useCallback, useState } from "react";
import { convertFile, type ConvertOptions } from "../lib/tauri";
import type {
  AppErrorInfo,
  ConversionResult,
  FileFormat,
  TaskStatus,
} from "../types/conversion";

export function useConversion(
  inputPath: string | null,
  outputFormat: FileFormat | null,
  options?: ConvertOptions,
) {
  const [status, setStatus] = useState<TaskStatus>("idle");
  const [result, setResult] = useState<ConversionResult | null>(null);
  const [errorInfo, setErrorInfo] = useState<AppErrorInfo | null>(null);

  const convert = useCallback(async () => {
    if (!inputPath || !outputFormat) return;
    setStatus("converting");
    setErrorInfo(null);
    setResult(null);
    try {
      const res = await convertFile(inputPath, outputFormat, options);
      setResult(res);
      setStatus("success");
    } catch (e) {
      const err = e as { code?: string; message?: string };
      setErrorInfo({
        code: err.code ?? "conversionFailed",
        message: err.message ?? "The conversion failed.",
      });
      setStatus("failed");
    }
  }, [inputPath, outputFormat, options]);

  const reset = useCallback(() => {
    setStatus("idle");
    setResult(null);
    setErrorInfo(null);
  }, []);

  return { status, result, errorInfo, convert, reset };
}
