import { useI18n } from "../i18n";
import { formatBytes, formatLabel } from "../lib/format";
import type { ListItem } from "../hooks/useFileList";
import { Button, IconButton } from "./Button";
import {
  ArrowDownIcon,
  ArrowUpIcon,
  CloseIcon,
  PlusIcon,
} from "./icons";

interface FileListProps {
  items: ListItem[];
  dragging: boolean;
  loading: boolean;
  onPick: () => void;
  onRemove: (index: number) => void;
  onClear: () => void;
  onMove: (index: number, dir: -1 | 1) => void;
}

export function FileList({
  items,
  dragging,
  loading,
  onPick,
  onRemove,
  onClear,
  onMove,
}: FileListProps) {
  const { t } = useI18n();

  if (items.length === 0) {
    return (
      <button
        type="button"
        onClick={onPick}
        disabled={loading}
        className={`w-full rounded-2xl border-2 border-dashed px-6 py-10 text-center transition-all disabled:cursor-wait ${
          dragging
            ? "border-accent-strong bg-accent-soft"
            : "border-line-strong bg-surface hover:border-accent-strong hover:bg-accent-soft/50"
        }`}
      >
        <p className="text-sm text-ink-soft">{t("pdfTools.dropHere")}</p>
      </button>
    );
  }

  return (
    <div className="rounded-2xl border border-line bg-surface p-4">
      <div className="mb-3 flex items-center justify-between">
        <Button variant="secondary" className="!h-8 px-3 text-xs" onClick={onPick}>
          <PlusIcon className="h-3.5 w-3.5" />
          {t("pdfTools.addFiles")}
        </Button>
        <Button variant="ghost" className="!h-8 px-3 text-xs" onClick={onClear}>
          {t("pdfTools.clearAll")}
        </Button>
      </div>

      <ul className="space-y-1.5">
        {items.map((item, index) => (
          <li
            key={`${item.path}-${index}`}
            className="flex items-center gap-2 rounded-xl border border-line bg-surface px-3 py-2"
          >
            <span className="w-5 shrink-0 text-center text-xs tabular-nums text-ink-faint">
              {index + 1}
            </span>
            <div className="min-w-0 flex-1">
              <p className="truncate text-sm font-medium" title={item.name}>
                {item.name}
              </p>
              <p className="mt-0.5 text-xs text-ink-soft">
                {item.file && !item.invalid ? (
                  <>
                    {item.file.format
                      ? formatLabel(item.file.format)
                      : item.file.extension.toUpperCase()}
                    {" · "}
                    {formatBytes(item.file.size)}
                  </>
                ) : (
                  <span className="text-danger">{t("pdfTools.invalidFile")}</span>
                )}
              </p>
            </div>
            <div className="flex shrink-0 items-center gap-0.5">
              <IconButton
                title={t("pdfTools.moveUp")}
                disabled={index === 0}
                onClick={() => onMove(index, -1)}
              >
                <ArrowUpIcon className="h-3.5 w-3.5" />
              </IconButton>
              <IconButton
                title={t("pdfTools.moveDown")}
                disabled={index === items.length - 1}
                onClick={() => onMove(index, 1)}
              >
                <ArrowDownIcon className="h-3.5 w-3.5" />
              </IconButton>
              <IconButton
                title={t("pdfTools.removeFile")}
                onClick={() => onRemove(index)}
              >
                <CloseIcon className="h-3.5 w-3.5" />
              </IconButton>
            </div>
          </li>
        ))}
      </ul>
    </div>
  );
}
