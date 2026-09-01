import { useCallback, useEffect, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { availableFormats, inspectFile, pickFile } from "../lib/tauri";
import type { AppErrorInfo, DetectedFile, FileFormat } from "../types/conversion";

function toErrorInfo(e: unknown): AppErrorInfo {
  const err = e as { code?: string; message?: string };
  return {
    code: err.code ?? "internal",
    message: err.message ?? "An unexpected error occurred.",
  };
}

export function useFileSelection(enabled = true) {
  const [file, setFile] = useState<DetectedFile | null>(null);
  const [formats, setFormats] = useState<FileFormat[]>([]);
  const [errorInfo, setErrorInfo] = useState<AppErrorInfo | null>(null);
  const [multiNotice, setMultiNotice] = useState(false);
  const [dragging, setDragging] = useState(false);
  const [loading, setLoading] = useState(false);

  const loadPath = useCallback(async (path: string) => {
    setLoading(true);
    setErrorInfo(null);
    setMultiNotice(false);
    try {
      const detected = await inspectFile(path);
      setFile(detected);
      setFormats([]);
      if (detected.format) {
        setFormats(await availableFormats(detected.format));
      }
    } catch (e) {
      setFile(null);
      setFormats([]);
      setErrorInfo(toErrorInfo(e));
    } finally {
      setLoading(false);
    }
  }, []);

  const loadPaths = useCallback(
    async (paths: string[]) => {
      if (paths.length === 0) return;
      if (paths.length > 1) setMultiNotice(true);
      await loadPath(paths[0]);
    },
    [loadPath],
  );

  useEffect(() => {
    if (!enabled) return;
    let unlisten: (() => void) | undefined;
    let cancelled = false;

    getCurrentWebview()
      .onDragDropEvent((event) => {
        if (cancelled) return;
        const type = event.payload.type;
        if (type === "enter" || type === "over") {
          setDragging(true);
        } else if (type === "leave") {
          setDragging(false);
        } else if (type === "drop") {
          setDragging(false);
          void loadPaths(event.payload.paths);
        }
      })
      .then((fn) => {
        if (cancelled) fn();
        else unlisten = fn;
      });

    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [loadPaths, enabled]);

  const onPickClick = useCallback(async () => {
    try {
      const path = await pickFile();
      if (path) void loadPaths([path]);
    } catch (e) {
      setErrorInfo(toErrorInfo(e));
    }
  }, [loadPaths]);

  const clear = useCallback(() => {
    setFile(null);
    setFormats([]);
    setErrorInfo(null);
    setMultiNotice(false);
  }, []);

  return {
    file,
    formats,
    errorInfo,
    multiNotice,
    dragging,
    loading,
    onPickClick,
    clear,
  };
}
