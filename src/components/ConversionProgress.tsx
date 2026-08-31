import { useI18n } from "../i18n";
import { SpinnerIcon } from "./icons";

interface ConversionProgressProps {
  /** 0..100 when determinate; omit for an indeterminate bar. */
  progress?: number;
}

export function ConversionProgress({ progress }: ConversionProgressProps) {
  const { t } = useI18n();

  return (
    <div className="rounded-2xl border border-line bg-surface p-5">
      <div className="flex items-center gap-3">
        <SpinnerIcon className="h-4 w-4 text-accent-strong" />
        <p className="text-sm font-medium">{t("action.converting")}</p>
        {typeof progress === "number" && (
          <span className="ml-auto text-xs tabular-nums text-ink-soft">
            {Math.round(progress)}%
          </span>
        )}
      </div>
      <div className="mt-4 h-1.5 w-full overflow-hidden rounded-full bg-accent-soft">
        <div
          className="h-full rounded-full bg-accent-strong"
          style={
            typeof progress === "number"
              ? { width: `${Math.max(2, Math.min(progress, 100))}%` }
              : {
                  width: "40%",
                  animation: "moushift-indeterminate 1.2s ease-in-out infinite",
                }
          }
        />
      </div>
    </div>
  );
}
