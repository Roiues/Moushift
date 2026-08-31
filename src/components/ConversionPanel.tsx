import { useEffect, useState } from "react";
import { useI18n } from "../i18n";
import type { DetectedFile, FileFormat } from "../types/conversion";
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
  const { status, result, errorInfo, convert, reset } = useConversion(
    file.path,
    outputFormat,
  );

  useEffect(() => {
    setOutputFormat(formats[0] ?? null);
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
