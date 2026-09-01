import { useI18n } from "../i18n";
import type { DetectedFile } from "../types/conversion";
import { formatBytes, formatLabel } from "../lib/format";
import { IconButton } from "./Button";
import { CloseIcon, FileIcon } from "./icons";

interface SelectedFileCardProps {
  file: DetectedFile;
  onClear: () => void;
}

export function SelectedFileCard({ file, onClear }: SelectedFileCardProps) {
  const { t } = useI18n();
  const categoryLabel = t(`category.${file.category}`);

  return (
    <div className="rounded-2xl border border-line bg-surface p-5 shadow-sm shadow-black/[0.02]">
      <div className="flex items-center gap-4">
        <div className="grid h-12 w-12 shrink-0 place-items-center rounded-xl bg-accent-soft text-accent-ink">
          <FileIcon className="h-5 w-5" />
        </div>
        <div className="min-w-0 flex-1">
          <p className="truncate text-sm font-medium" title={file.name}>
            {file.name}
          </p>
          <p className="mt-0.5 text-xs text-ink-soft">
            {file.format ? formatLabel(file.format) : file.extension.toUpperCase() || categoryLabel}
            {file.category === "pdf" && file.pageCount != null
              ? ` · ${file.pageCount} ${t("card.pages")}`
              : ""}
            {" · "}
            {formatBytes(file.size)}
          </p>
        </div>
        <IconButton title={t("card.remove")} onClick={onClear} className="shrink-0">
          <CloseIcon />
        </IconButton>
      </div>

      <div className="mt-4 flex flex-wrap gap-2 text-xs">
        <span className="rounded-full bg-surface-muted px-3 py-1 text-ink-soft">
          {t("card.type")}: {categoryLabel}
        </span>
        {file.format && (
          <span className="rounded-full bg-surface-muted px-3 py-1 text-ink-soft">
            {t("card.source")}: {formatLabel(file.format)}
          </span>
        )}
        <span className="rounded-full bg-surface-muted px-3 py-1 text-ink-soft">
          {t("card.size")}: {formatBytes(file.size)}
        </span>
      </div>
    </div>
  );
}
