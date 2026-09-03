import { useEffect, useMemo, useState } from "react";
import { useI18n } from "../i18n";
import type { DetectedFile, FileFormat, PdfQuality } from "../types/conversion";
import { useConversionTasks } from "../hooks/useConversionTasks";
import {
  chooseOutputDirectory,
  getSettings,
  type ConversionTask,
} from "../lib/scheduler";
import { Button } from "./Button";
import { ConversionFailure, ConversionSuccess } from "./ConversionResult";
import { ConversionProgress } from "./ConversionProgress";
import { FormatSelector } from "./FormatSelector";
import { AlertIcon, FolderIcon } from "./icons";

interface ConversionPanelProps {
  file: DetectedFile;
  formats: FileFormat[];
}

/**
 * Single-file conversion panel backed by the queue scheduler.
 *
 * Unlike the legacy `useConversion` hook (which called `convert_file`
 * directly), this panel submits via `submit_conversion`, finds its task in
 * the shared task store, and renders status/progress/cancel off the
 * scheduler's state. All conversions therefore show up in the global
 * `TaskList` and can be cancelled mid-flight.
 */
export function ConversionPanel({ file, formats }: ConversionPanelProps) {
  const { t } = useI18n();
  const [outputFormat, setOutputFormat] = useState<FileFormat | null>(
    formats[0] ?? null,
  );
  const [quality, setQuality] = useState<PdfQuality>("standard");
  const [pageRange, setPageRange] = useState("");
  const [outputDirectory, setOutputDirectory] = useState<string | null>(null);
  const isPdf = file.category === "pdf";

  const { tasks, submit, cancel } = useConversionTasks();

  // The task id this panel most recently submitted. We track it so the
  // panel shows *its own* task's state, not someone else's.
  const [activeTaskId, setActiveTaskId] = useState<string | null>(null);

  // Load app settings once to seed defaults. The user's in-panel choices
  // override these initial values at submit time.
  useEffect(() => {
    getSettings()
      .then((s) => {
        if (s.defaultOutputDirectory) {
          setOutputDirectory(s.defaultOutputDirectory);
        }
        if (s.defaultQuality && isPdf) {
          setQuality(s.defaultQuality >= 300 ? "high" : "standard");
        }
        if (s.defaultFormat && formats.includes(s.defaultFormat as FileFormat)) {
          setOutputFormat(s.defaultFormat as FileFormat);
        }
      })
      .catch((e) => console.error("failed to load settings for conversion panel", e));
    // Only run once on mount; we don't re-seed when the file changes because
    // the user may have already customized the panel.
  }, []);

  const activeTask: ConversionTask | null = useMemo(
    () => tasks.find((t) => t.id === activeTaskId) ?? null,
    [tasks, activeTaskId],
  );

  // Derive the panel's local status from the scheduler task.
  const status: "idle" | "converting" | "success" | "failed" | "cancelled" =
    useMemo(() => {
      if (!activeTask) return "idle";
      switch (activeTask.status) {
        case "pending":
        case "queued":
        case "running":
        case "converting":
          return "converting";
        case "success":
          return "success";
        case "failed":
          return "failed";
        case "cancelled":
          return "cancelled";
      }
    }, [activeTask]);

  const options = useMemo(
    () =>
      isPdf
        ? { quality, pageRange: pageRange.trim() || undefined }
        : undefined,
    [isPdf, quality, pageRange],
  );

  // Reset panel state when the file changes.
  useEffect(() => {
    setOutputFormat(formats[0] ?? null);
    setQuality("standard");
    setPageRange("");
    setActiveTaskId(null);
    // Don't reset outputDirectory — users typically pick a folder once and
    // convert many files into it.
  }, [formats, file.path]);

  const [submitError, setSubmitError] = useState<string | null>(null);

  const handlePickOutputDirectory = async () => {
    try {
      const picked = await chooseOutputDirectory();
      if (picked) setOutputDirectory(picked);
    } catch (e) {
      setSubmitError(String(e));
    }
  };

  const handleClearOutputDirectory = () => setOutputDirectory(null);

  const handleConvert = async () => {
    if (!outputFormat) return;
    setSubmitError(null);
    try {
      const id = await submit({
        inputPath: file.path,
        outputFormat,
        pageRange: options?.pageRange,
        quality: options?.quality,
            outputDirectory: outputDirectory ?? undefined,
      });
      setActiveTaskId(id);
    } catch (e) {
      // The backend rejected the submission (e.g. unsupported pair). Show
      // the error inline so the user knows why nothing started.
      setSubmitError(String(e));
    }
  };

  const handleReset = () => setActiveTaskId(null);

  const handleCancel = async () => {
    if (!activeTaskId) return;
    try {
      await cancel(activeTaskId);
    } catch (e) {
      console.error("cancel_conversion failed", e);
    }
  };

  return (
    <div className="rounded-2xl border border-line bg-surface p-5 shadow-sm shadow-black/[0.02]">
      {status === "idle" && (
        <>
          <FormatSelector
            formats={formats}
            value={outputFormat}
            onChange={setOutputFormat}
          />

          {isPdf && (
            <div className="mt-4 space-y-3">
              <div className="flex items-center gap-3">
                <span className="shrink-0 text-sm text-ink-soft">
                  {t("pdf.quality")}
                </span>
                <select
                  value={quality}
                  onChange={(e) => setQuality(e.target.value as PdfQuality)}
                  className="h-10 min-w-0 flex-1 appearance-none rounded-xl border border-line bg-surface pl-3 pr-3 text-sm font-medium text-ink outline-none transition-colors hover:border-line-strong focus:border-accent-strong focus:ring-2 focus:ring-accent/40"
                >
                  <option value="standard">{t("pdf.qualityStandard")}</option>
                  <option value="high">{t("pdf.qualityHigh")}</option>
                </select>
              </div>
              <div className="flex items-center gap-3">
                <span className="shrink-0 text-sm text-ink-soft">
                  {t("pdf.pageRange")}
                </span>
                <input
                  type="text"
                  value={pageRange}
                  onChange={(e) => setPageRange(e.target.value)}
                  placeholder={t("pdf.pageRangePlaceholder")}
                  spellCheck={false}
                  className="h-10 min-w-0 flex-1 rounded-xl border border-line bg-surface px-3 text-sm text-ink outline-none transition-colors placeholder:text-ink-faint hover:border-line-strong focus:border-accent-strong focus:ring-2 focus:ring-accent/40"
                />
              </div>
            </div>
          )}

          <div className="mt-4 space-y-2">
            <span className="text-sm text-ink-soft">{t("output.title")}</span>
            {outputDirectory ? (
              <div className="flex items-center gap-2">
                <p
                  className="min-w-0 flex-1 truncate rounded-lg border border-line bg-surface px-3 py-2 font-mono text-xs text-ink-soft"
                  title={outputDirectory}
                >
                  {outputDirectory}
                </p>
                <Button
                  variant="ghost"
                  onClick={handleClearOutputDirectory}
                >
                  {t("output.clear")}
                </Button>
              </div>
            ) : (
              <div className="flex items-center gap-2">
                <p className="min-w-0 flex-1 rounded-lg border border-dashed border-line bg-surface/50 px-3 py-2 text-xs text-ink-faint">
                  {t("output.followInput")}
                </p>
                <Button
                  variant="secondary"
                  onClick={() => void handlePickOutputDirectory()}
                >
                  <FolderIcon className="h-4 w-4" />
                  {t("output.choose")}
                </Button>
              </div>
            )}
          </div>

          <Button
            className="mt-4 w-full"
            disabled={!outputFormat || formats.length === 0}
            onClick={() => void handleConvert()}
          >
            {t("action.convert")}
          </Button>

          {submitError && (
            <p className="mt-3 rounded-lg border border-red-200 bg-red-50 px-3 py-2 text-sm text-red-600 dark:border-red-900 dark:bg-red-950 dark:text-red-400">
              {submitError}
            </p>
          )}
        </>
      )}

      {status === "converting" && activeTask && (
        <div className="space-y-3">
          <ConversionProgress
            progress={Math.round(activeTask.progress * 100)}
          />
          <Button
            className="w-full"
            onClick={() => void handleCancel()}
          >
            Cancel
          </Button>
        </div>
      )}

      {status === "success" && activeTask?.outputPath && (
        <ConversionSuccess
          result={{
            taskId: activeTask.id,
            inputPath: activeTask.inputPath,
            outputPath: activeTask.outputPath,
            outputFormat: activeTask.outputFormat,
            sizeBytes: 0,
            durationMs:
              activeTask.finishedAt && activeTask.startedAt
                ? (activeTask.finishedAt - activeTask.startedAt) * 1000
                : 0,
            outputPaths: activeTask.outputPaths,
          }}
          onAgain={handleReset}
        />
      )}

      {status === "failed" && activeTask && (
        <div className="space-y-3">
          <AlertIcon className="sr-only" />
          <ConversionFailure
            error={{
              code: "conversionFailed",
              message: activeTask.error ?? "The conversion failed.",
            }}
            onRetry={() => void handleConvert()}
          />
        </div>
      )}

      {status === "cancelled" && activeTask && (
        <div className="space-y-3">
          <p className="text-sm text-ink-soft">
            {activeTask.error ?? "Conversion cancelled."}
          </p>
          <Button className="w-full" onClick={handleReset}>
            {t("result.convertAgain")}
          </Button>
        </div>
      )}
    </div>
  );
}
