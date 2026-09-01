import { openPath, revealItemInDir } from "@tauri-apps/plugin-opener";
import { useI18n } from "../i18n";
import type { AppErrorInfo, ConversionResult } from "../types/conversion";
import { formatBytes } from "../lib/format";
import { Button } from "./Button";
import { AlertIcon, CheckIcon, ExternalIcon, FolderIcon, RefreshIcon } from "./icons";

interface ConversionSuccessProps {
  result: ConversionResult;
  onAgain: () => void;
}

export function ConversionSuccess({ result, onAgain }: ConversionSuccessProps) {
  const { t } = useI18n();
  const outputs = result.outputPaths?.length ? result.outputPaths : [result.outputPath];
  const multi = outputs.length > 1;

  return (
    <div className="rounded-2xl border border-line bg-surface p-5">
      <div className="flex items-center gap-2.5">
        <span className="grid h-7 w-7 place-items-center rounded-full bg-success-soft text-success">
          <CheckIcon className="h-4 w-4" />
        </span>
        <p className="text-sm font-medium">{t("result.success")}</p>
        <span className="ml-auto text-xs text-ink-faint">
          {multi ? `${outputs.length} ${t("pdfTools.fileCount")} · ` : ""}
          {formatBytes(result.sizeBytes)}
        </span>
      </div>

      <div className="mt-3 space-y-1.5">
        {outputs.slice(0, 6).map((path) => (
          <p
            key={path}
            className="truncate rounded-lg bg-surface-muted px-3 py-2 font-mono text-xs text-ink-soft"
            title={path}
          >
            {path}
          </p>
        ))}
        {outputs.length > 6 && (
          <p className="px-3 text-xs text-ink-faint">
            +{outputs.length - 6} {t("pdfTools.fileCount")}
          </p>
        )}
      </div>

      <div className="mt-4 flex flex-wrap gap-2">
        <Button
          variant="secondary"
          onClick={() => void (multi ? revealItemInDir(result.outputPath) : openPath(result.outputPath))}
        >
          {multi ? <FolderIcon className="h-4 w-4" /> : <ExternalIcon className="h-4 w-4" />}
          {multi ? t("result.openFolder") : t("result.openFile")}
        </Button>
        <Button variant="secondary" onClick={() => void revealItemInDir(result.outputPath)}>
          <FolderIcon className="h-4 w-4" />
          {t("result.openFolder")}
        </Button>
        <Button variant="ghost" onClick={onAgain}>
          <RefreshIcon className="h-4 w-4" />
          {t("result.convertAgain")}
        </Button>
      </div>
    </div>
  );
}

interface ConversionFailureProps {
  error: AppErrorInfo;
  onRetry: () => void;
}

export function ConversionFailure({ error, onRetry }: ConversionFailureProps) {
  const { t } = useI18n();
  const localized = t(`error.${error.code}`, error.message);

  return (
    <div className="rounded-2xl border border-danger/30 bg-danger-soft p-5">
      <div className="flex items-center gap-2.5 text-danger">
        <AlertIcon className="h-4 w-4" />
        <p className="text-sm font-medium">{t("result.failure")}</p>
      </div>
      <p className="mt-2 text-sm text-ink-soft">{localized}</p>
      <div className="mt-4">
        <Button variant="secondary" onClick={onRetry}>
          <RefreshIcon className="h-4 w-4" />
          {t("result.retry")}
        </Button>
      </div>
    </div>
  );
}
