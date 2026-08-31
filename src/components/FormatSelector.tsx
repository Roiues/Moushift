import { useI18n } from "../i18n";
import type { FileFormat } from "../types/conversion";
import { formatLabel } from "../lib/format";
import { ChevronDownIcon } from "./icons";

interface FormatSelectorProps {
  formats: FileFormat[];
  value: FileFormat | null;
  onChange: (format: FileFormat) => void;
}

export function FormatSelector({ formats, value, onChange }: FormatSelectorProps) {
  const { t } = useI18n();

  return (
    <div className="flex items-center gap-3">
      <span className="shrink-0 text-sm text-ink-soft">{t("card.convertTo")}</span>
      <div className="relative min-w-0 flex-1">
        <select
          value={value ?? ""}
          onChange={(e) => onChange(e.target.value as FileFormat)}
          disabled={formats.length === 0}
          className="h-10 w-full appearance-none rounded-xl border border-line bg-surface pl-3 pr-9 text-sm font-medium text-ink outline-none transition-colors hover:border-line-strong focus:border-accent-strong focus:ring-2 focus:ring-accent/40 disabled:cursor-not-allowed disabled:opacity-60"
        >
          {formats.length === 0 && <option value="">—</option>}
          {formats.map((f) => (
            <option key={f} value={f}>
              {formatLabel(f)}
            </option>
          ))}
        </select>
        <ChevronDownIcon className="pointer-events-none absolute right-3 top-1/2 h-4 w-4 -translate-y-1/2 text-ink-faint" />
      </div>
    </div>
  );
}
