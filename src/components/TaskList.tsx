import { useState } from "react";
import { useI18n } from "../i18n";
import { openFile, revealInFolder, type ConversionTask } from "../lib/scheduler";
import { ConversionProgress } from "./ConversionProgress";
import { Button } from "./Button";
import { AlertIcon, ExternalIcon, FolderIcon } from "./icons";

interface TaskListProps {
  tasks: ConversionTask[];
  onCancel: (taskId: string) => void;
}

function StatusBadge({ status }: { status: ConversionTask["status"] }) {
  const { t } = useI18n();
  const colors: Record<ConversionTask["status"], string> = {
    pending: "bg-surface-muted text-ink-soft",
    queued: "bg-surface-muted text-ink-soft",
    running: "bg-accent-soft text-accent-strong",
    converting: "bg-accent-soft text-accent-strong",
    success:
      "bg-emerald-100 text-emerald-700 dark:bg-emerald-900/40 dark:text-emerald-300",
    failed: "bg-red-100 text-red-700 dark:bg-red-900/40 dark:text-red-300",
    cancelled:
      "bg-amber-100 text-amber-700 dark:bg-amber-900/40 dark:text-amber-300",
  };
  const key =
    status === "converting" ? "tasks.status.running" : `tasks.status.${status}`;
  return (
    <span
      className={`inline-flex items-center rounded-full px-2 py-0.5 text-xs font-medium ${colors[status]}`}
    >
      {t(key)}
    </span>
  );
}

function CancelButton({ onConfirm }: { onConfirm: () => void }) {
  const { t } = useI18n();
  const [confirming, setConfirming] = useState(false);

  if (!confirming) {
    return (
      <button
        type="button"
        onClick={() => setConfirming(true)}
        className="shrink-0 rounded-lg border border-line px-2.5 py-1 text-xs font-medium text-ink-soft transition-colors hover:bg-surface-muted hover:text-ink"
      >
        {t("tasks.cancel")}
      </button>
    );
  }

  return (
    <span className="flex shrink-0 items-center gap-1">
      <span className="text-xs text-ink-soft">{t("tasks.cancelConfirm")}</span>
      <button
        type="button"
        onClick={() => {
          setConfirming(false);
          onConfirm();
        }}
        className="rounded-lg border border-danger/40 bg-danger-soft px-2 py-1 text-xs font-medium text-danger transition-colors hover:bg-danger/10"
      >
        {t("tasks.cancelConfirmYes")}
      </button>
      <button
        type="button"
        onClick={() => setConfirming(false)}
        className="rounded-lg border border-line px-2 py-1 text-xs font-medium text-ink-soft transition-colors hover:bg-surface-muted"
      >
        {t("tasks.cancelConfirmNo")}
      </button>
    </span>
  );
}

function formatDuration(durationMs: number | null): string | null {
  if (durationMs === null || durationMs < 0) return null;
  if (durationMs < 1000) return `${durationMs} ms`;
  return `${(durationMs / 1000).toFixed(1)} s`;
}

function formatBytes(sizeBytes: number | null): string | null {
  if (sizeBytes === null || sizeBytes < 0) return null;
  if (sizeBytes < 1024) return `${sizeBytes} B`;
  const units = ["KB", "MB", "GB"];
  let value = sizeBytes;
  let unit = "B";
  for (const next of units) {
    value /= 1024;
    unit = next;
    if (value < 1024 || next === "GB") break;
  }
  return `${value.toFixed(value >= 10 ? 0 : 1)} ${unit}`;
}

function TaskRow({
  task,
  onCancel,
  onRemove,
}: {
  task: ConversionTask;
  onCancel: () => void;
  onRemove: () => void;
}) {
  const { t } = useI18n();
  const [actionError, setActionError] = useState<string | null>(null);
  const isActive =
    task.status === "queued" ||
    task.status === "running" ||
    task.status === "converting" ||
    task.status === "pending";
  const isSuccess = task.status === "success";
  const isFailed = task.status === "failed";
  const pct = Math.round(task.progress * 100);

  return (
    <div className="rounded-xl border border-line bg-surface p-3">
      <div className="flex items-center gap-3">
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2">
            <p className="truncate text-sm font-medium text-ink">
              {task.inputName}
            </p>
            <StatusBadge status={task.status} />
          </div>
          <p className="mt-0.5 text-xs text-ink-faint">
            {task.inputFormat.toUpperCase()} → {task.outputFormat.toUpperCase()}
          </p>
          {(formatDuration(task.durationMs) || formatBytes(task.outputSizeBytes)) && (
            <p className="mt-1 text-xs tabular-nums text-ink-faint">
              {[formatDuration(task.durationMs), formatBytes(task.outputSizeBytes)]
                .filter(Boolean)
                .join(" · ")}
            </p>
          )}
        </div>
        {isActive && <CancelButton onConfirm={onCancel} />}
        {!isActive && (
          <button
            type="button"
            onClick={onRemove}
            className="shrink-0 rounded-lg border border-line px-2.5 py-1 text-xs font-medium text-ink-soft transition-colors hover:bg-surface-muted hover:text-ink"
            title={t("tasks.remove")}
          >
            {t("tasks.remove")}
          </button>
        )}
      </div>

      {isActive && (
        <div className="mt-2">
          <ConversionProgress progress={pct} />
        </div>
      )}

      {isSuccess && task.outputPath && (
        <div className="mt-3 space-y-2">
          <p
            className="truncate rounded-lg bg-surface-muted px-3 py-2 font-mono text-xs text-ink-soft"
            title={task.outputPath}
          >
            {task.outputPath}
          </p>
          {task.outputPaths.length > 1 && (
            <p className="px-1 text-xs text-ink-faint">
              +{task.outputPaths.length - 1} more
            </p>
          )}
          <div className="flex gap-2">
            <Button
              variant="secondary"
              onClick={() => {
                const path = task.outputPath;
                if (path) void openFile(path).catch((e) => setActionError(String(e)));
              }}
            >
              <ExternalIcon className="h-4 w-4" />
              {t("tasks.openFile")}
            </Button>
            <Button
              variant="ghost"
              onClick={() => {
                const path = task.outputPath;
                if (path) void revealInFolder(path).catch((e) => setActionError(String(e)));
              }}
            >
              <FolderIcon className="h-4 w-4" />
              {t("tasks.openFolder")}
            </Button>
          </div>
          {actionError && (
            <p className="text-xs text-red-500">{actionError}</p>
          )}
        </div>
      )}

      {isFailed && task.error && (
        <div className="mt-3 rounded-lg border border-danger/30 bg-danger-soft p-3">
          <div className="flex items-center gap-2 text-danger">
            <AlertIcon className="h-3.5 w-3.5" />
            <p className="text-xs font-medium">{t("tasks.errorDetails")}</p>
          </div>
          <p className="mt-1 break-words text-xs text-ink-soft">
            {task.error}
          </p>
        </div>
      )}
    </div>
  );
}

export function TaskList({ tasks, onCancel }: TaskListProps) {
  const { t } = useI18n();
  const [removedIds, setRemovedIds] = useState<Set<string>>(new Set());

  if (tasks.length === 0) {
    return (
      <div className="rounded-2xl border border-dashed border-line bg-surface/50 p-10 text-center">
        <p className="text-sm font-medium text-ink-soft">{t("tasks.empty")}</p>
        <p className="mt-1 text-xs text-ink-faint">{t("tasks.emptyHint")}</p>
      </div>
    );
  }

  const visibleTasks = tasks.filter((task) => !removedIds.has(task.id));

  const handleRemove = (taskId: string) => {
    setRemovedIds((prev) => new Set(prev).add(taskId));
  };

  return (
    <div className="space-y-2">
      {visibleTasks.map((task) => (
        <TaskRow
          key={task.id}
          task={task}
          onCancel={() => onCancel(task.id)}
          onRemove={() => handleRemove(task.id)}
        />
      ))}
    </div>
  );
}
