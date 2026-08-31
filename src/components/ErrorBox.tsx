import { useI18n } from "../i18n";
import type { AppErrorInfo } from "../types/conversion";
import { AlertIcon } from "./icons";

interface ErrorBoxProps {
  error: AppErrorInfo;
}

export function ErrorBox({ error }: ErrorBoxProps) {
  const { t } = useI18n();
  const localized = t(`error.${error.code}`, error.message);

  return (
    <div className="flex items-start gap-3 rounded-2xl border border-danger/30 bg-danger-soft p-4">
      <span className="mt-0.5 shrink-0 text-danger">
        <AlertIcon className="h-4 w-4" />
      </span>
      <p className="text-sm text-ink-soft">{localized}</p>
    </div>
  );
}
