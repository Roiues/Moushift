import { useEffect, useMemo, useState } from "react";
import { useI18n } from "../i18n";
import type { DetectedFile, FileFormat, PdfQuality } from "../types/conversion";
import { useConversion } from "../hooks/useConversion";
import { Button } from "./Button";
import { ConversionFailure, ConversionSuccess } from "./ConversionResult";
import { ConversionProgress } from "./ConversionProgress";
import { FormatSelector } from "./FormatSelector";
import { AlertIcon } from "./icons";

interface ConversionPanelProps {
  file: DetectedFile;
  formats: FileFormat[];
}

export function ConversionPanel({ file, formats }: ConversionPanelProps) {
  const { t } = useI18n();
  const [outputFormat, setOutputFormat] = useState<FileFormat | null>(
    formats[0] ?? null,
  );
  const [quality, setQuality] = useState<PdfQuality>("standard");
  const [pageRange, setPageRange] = useState("");
  const isPdf = file.category === "pdf";

  const options = useMemo(
    () =>
      isPdf
        ? { quality, pageRange: pageRange.trim() || undefined }
        : undefined,
    [isPdf, quality, pageRange],
  );

  const { status, result, errorInfo, convert, reset } = useConversion(
    file.path,
    outputFormat,
    options,
  );

  useEffect(() => {
    setOutputFormat(formats[0] ?? null);
    setQuality("standard");
    setPageRange("");
    reset();
  }, [formats, file.path, reset]);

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

          <Button
            className="mt-4 w-full"
            disabled={!outputFormat || formats.length === 0}
            onClick={() => void convert()}
          >
            {t("action.convert")}
          </Button>
        </>
      )}

      {status === "converting" && <ConversionProgress />}

      {status === "success" && result && (
        <ConversionSuccess result={result} onAgain={reset} />
      )}

      {status === "failed" && errorInfo && (
        <div className="space-y-3">
          <AlertIcon className="sr-only" />
          <ConversionFailure error={errorInfo} onRetry={() => void convert()} />
        </div>
      )}
    </div>
  );
}
