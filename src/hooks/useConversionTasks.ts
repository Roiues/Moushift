import { useCallback, useEffect, useRef, useState } from "react";
import {
  cancelConversion,
  getAllConversionTasks,
  getConversionHistory,
  getSettings,
  onConversionProgress,
  submitConversion,
  type ConversionTask,
  type ProgressNotification,
  type SubmitConversionRequest,
} from "../lib/scheduler";

interface TasksState {
  /** Tasks keyed by id. Newest first when iterated via `orderedIds`. */
  byId: Record<string, ConversionTask>;
  orderedIds: string[];
  /** True after the first successful full snapshot pull. */
  hydrated: boolean;
}

const INITIAL: TasksState = {
  byId: {},
  orderedIds: [],
  hydrated: false,
};

function isTerminal(status: ConversionTask["status"]): boolean {
  return (
    status === "success" || status === "failed" || status === "cancelled"
  );
}

/**
 * Frontend store for the conversion queue.
 *
 * Subscribes to the backend's `conversion-progress` event for live
 * progress, and pulls full snapshots via `get_all_conversion_tasks`:
 *
 * - On mount (initial hydration).
 * - After a broadcast `Lagged` (we can't detect it directly from the
 *   frontend, so we re-pull on every progress event for an unknown task
 *   id — that means we missed a submit or a terminal transition).
 * - On demand via `refresh()`.
 */
export function useConversionTasks() {
  const [state, setState] = useState<TasksState>(INITIAL);
  // Track the latest state in a ref so the event handler always sees it
  // without re-subscribing.
  const stateRef = useRef(state);
  stateRef.current = state;

  const refresh = useCallback(async () => {
    try {
      const tasks = await getAllConversionTasks();
      setState((prev) => {
        const byId = { ...prev.byId };
        for (const t of tasks) {
          byId[t.id] = t;
        }
        const orderedIds = Object.values(byId)
          .sort((a, b) => b.createdAt - a.createdAt)
          .map((t) => t.id);
        return { byId, orderedIds, hydrated: true };
      });
    } catch (e) {
      console.error("failed to refresh conversion tasks", e);
    }
  }, []);

  const loadHistory = useCallback(async () => {
    try {
      const settings = await getSettings();
      const history = await getConversionHistory(settings.historyLimit);
      setState((prev) => {
        const byId = { ...prev.byId };
        for (const t of history) {
          // Only add history entries for tasks we don't already have in
          // runtime state; runtime always wins for the same id.
          if (!byId[t.id]) {
            byId[t.id] = t;
          }
        }
        const orderedIds = Object.values(byId)
          .sort((a, b) => b.createdAt - a.createdAt)
          .map((t) => t.id);
        return { ...prev, byId, orderedIds, hydrated: true };
      });
    } catch (e) {
      console.error("failed to load conversion history", e);
    }
  }, []);

  // Initial hydration: history once, then runtime snapshot.
  useEffect(() => {
    void loadHistory().then(() => refresh());
  }, [loadHistory, refresh]);

  // Subscribe to progress events. Progress events only update `progress`
  // for tasks we already know about; an event for an unknown id means we
  // missed something (e.g. Lagged) and triggers a full re-pull.
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | null = null;

    onConversionProgress((n: ProgressNotification) => {
      if (cancelled) return;
      const known = stateRef.current.byId[n.taskId];
      if (!known) {
        // We've never heard of this task — pull the full snapshot.
        void refresh();
        return;
      }
      if (n.event.kind !== "determinate") return;
      if (isTerminal(known.status)) return;
      // Narrow the event so TS knows `ratio` is present.
      const ratio = n.event.ratio;

      setState((prev) => {
        const existing = prev.byId[n.taskId];
        if (!existing) return prev;
        const updated: ConversionTask = {
          ...existing,
          progress: ratio,
        };
        return { ...prev, byId: { ...prev.byId, [n.taskId]: updated } };
      });
    })
      .then((u) => {
        if (cancelled) {
          u();
        } else {
          unlisten = u;
        }
      })
      .catch((e) => console.error("failed to subscribe to progress", e));

    return () => {
      cancelled = true;
      if (unlisten) unlisten();
    };
  }, [refresh]);

  // Poll non-terminal tasks so status transitions (Queued → Running →
  // Success/Failed/Cancelled) are reflected even though only progress
  // events are broadcast. 500ms is cheap and feels snappy.
  useEffect(() => {
    const timer = setInterval(() => {
      const hasActive = stateRef.current.orderedIds.some(
        (id) => !isTerminal(stateRef.current.byId[id].status),
      );
      if (hasActive) void refresh();
    }, 500);
    return () => clearInterval(timer);
  }, [refresh]);

  const submit = useCallback(
    async (request: SubmitConversionRequest): Promise<string> => {
      const id = await submitConversion(request);
      // Pull so the new task shows up immediately in Queued state.
      await refresh();
      return id;
    },
    [refresh],
  );

  const cancel = useCallback(
    async (taskId: string): Promise<void> => {
      await cancelConversion(taskId);
      // The state transition happens asynchronously; the next poll will
      // pick it up. Trigger an immediate refresh for snappier UX.
      await refresh();
    },
    [refresh],
  );

  return {
    tasks: state.orderedIds.map((id) => state.byId[id]),
    hydrated: state.hydrated,
    submit,
    cancel,
    refresh,
  };
}
