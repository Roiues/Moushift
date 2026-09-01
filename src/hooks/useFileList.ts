import { useCallback, useEffect, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { inspectFile, pickFiles } from "../lib/tauri";
import type { DetectedFile } from "../types/conversion";

export interface ListItem {
  /** Null when the backend couldn't even inspect the file. */
  file: DetectedFile | null;
  path: string;
  name: string;
  invalid: boolean;
}

function baseName(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

/**
 * Multi-file list state used by the PDF Tools. Files are validated against the
 * expected category (`image` or `pdf`); invalid files stay visible and are
 * flagged instead of silently dropped.
 */
export function useFileList(expected: "image" | "pdf") {
  const [items, setItems] = useState<ListItem[]>([]);
  const [dragging, setDragging] = useState(false);
  const [loading, setLoading] = useState(false);

  const addPaths = useCallback(
    async (paths: string[]) => {
      if (!paths.length) return;
      setLoading(true);
      const next: ListItem[] = [];
      for (const p of paths) {
        try {
          const d = await inspectFile(p);
          const matches =
            expected === "pdf"
              ? d.category === "pdf"
              : d.category === "image";
          next.push({
            file: d,
            path: p,
            name: d.name,
            invalid: !matches || !d.isSupported,
          });
        } catch {
          next.push({ file: null, path: p, name: baseName(p), invalid: true });
        }
      }
      setItems((prev) => [...prev, ...next]);
      setLoading(false);
    },
    [expected],
  );

  const pick = useCallback(async () => {
    const paths = await pickFiles();
    if (paths.length) void addPaths(paths);
  }, [addPaths]);

  const remove = useCallback((index: number) => {
    setItems((prev) => prev.filter((_, i) => i !== index));
  }, []);

  const clear = useCallback(() => setItems([]), []);

  const move = useCallback((index: number, dir: -1 | 1) => {
    setItems((prev) => {
      const target = index + dir;
      if (target < 0 || target >= prev.length) return prev;
      const next = [...prev];
      const tmp = next[index];
      next[index] = next[target];
      next[target] = tmp;
      return next;
    });
  }, []);

  useEffect(() => {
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
          void addPaths(event.payload.paths);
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
  }, [addPaths]);

  const validPaths = items.filter((i) => !i.invalid).map((i) => i.path);
  const validCount = validPaths.length;
  const invalidCount = items.length - validCount;

  return {
    items,
    dragging,
    loading,
    pick,
    remove,
    clear,
    move,
    addPaths,
    validPaths,
    validCount,
    invalidCount,
  };
}
