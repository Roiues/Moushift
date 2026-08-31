import { useI18n } from "../i18n";
import { AlertIcon } from "./icons";

interface NoticeProps {
  kind: "comingSoon" | "unsupported";
}

export function Notice({ kind }: NoticeProps) {
  const { t } = useI18n();
  const titleKey = kind === "comingSoon" ? "comingSoon.title" : "unsupported.title";
  const bodyKey = kind === "comingSoon" ? "comingSoon.body" : "unsupported.body";

  return (
    <div className="flex items-start gap-3 rounded-2xl border border-line bg-surface p-5">
      <span className="grid h-8 w-8 shrink-0 place-items-center rounded-lg bg-accent-soft text-accent-ink">
        <AlertIcon className="h-4 w-4" />
      </span>
      <div className="min-w-0">
        <p className="text-sm font-medium">{t(titleKey)}</p>
        <p className="mt-1 text-sm text-ink-soft">{t(bodyKey)}</p>
      </div>
    </div>
  );
}
