import { useEffect, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { useI18n } from "../i18n";
import {
  chooseOutputDirectory,
  clearConversionHistory,
  getSettings,
  saveSettings,
  type AppSettings,
} from "../lib/scheduler";

export function SettingsPage() {
  const { t } = useI18n();
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [appVersion, setAppVersion] = useState(__APP_VERSION__);

  useEffect(() => {
    let active = true;
    getVersion()
      .then((version) => {
        if (active) setAppVersion(version);
      })
      .catch(() => {
        // Keep the build-time package version when the Tauri runtime is unavailable.
      });
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    getSettings()
      .then(setSettings)
      .catch((e) => setError(String(e)))
      .finally(() => setLoading(false));
  }, []);

  const update = <K extends keyof AppSettings>(key: K, value: AppSettings[K]) => {
    if (!settings) return;
    setSettings({ ...settings, [key]: value });
  };

  const handleSave = async () => {
    if (!settings) return;
    setSaving(true);
    setError(null);
    try {
      await saveSettings(settings);
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  };

  const handleChooseOutputDir = async () => {
    const dir = await chooseOutputDirectory();
    if (dir) {
      update("defaultOutputDirectory", dir);
    }
  };

  const [clearingHistory, setClearingHistory] = useState(false);
  const [historyCleared, setHistoryCleared] = useState(false);
  const handleClearHistory = async () => {
    setClearingHistory(true);
    setHistoryCleared(false);
    try {
      await clearConversionHistory();
      setHistoryCleared(true);
    } catch (e) {
      setError(String(e));
    } finally {
      setClearingHistory(false);
    }
  };

  if (loading) {
    return (
      <div className="flex items-center justify-center py-10 text-sm text-ink-soft">
        {t("settings.loading")}
      </div>
    );
  }

  if (error && !settings) {
    return (
      <div className="rounded-2xl border border-line bg-surface p-4 text-sm text-red-500">
        {error}
      </div>
    );
  }

  if (!settings) return null;

  return (
    <div className="space-y-6">
      <h2 className="text-lg font-semibold">{t("settings.title")}</h2>

      <section className="space-y-4 rounded-2xl border border-line bg-surface p-4">
        <h3 className="text-sm font-medium text-ink-soft">{t("settings.general")}</h3>

        <label className="block">
          <span className="text-sm">{t("settings.language")}</span>
          <select
            className="mt-1 w-full rounded-lg border border-line bg-bg px-3 py-2 text-sm"
            value={settings.language}
            onChange={(e) => update("language", e.target.value)}
          >
            <option value="en">English</option>
            <option value="zh-CN">中文</option>
          </select>
        </label>

        <label className="block">
          <span className="text-sm">{t("settings.theme")}</span>
          <select
            className="mt-1 w-full rounded-lg border border-line bg-bg px-3 py-2 text-sm"
            value={settings.theme}
            onChange={(e) => update("theme", e.target.value)}
          >
            <option value="system">{t("settings.themeSystem")}</option>
            <option value="light">{t("settings.themeLight")}</option>
            <option value="dark">{t("settings.themeDark")}</option>
          </select>
        </label>
      </section>

      <section className="space-y-4 rounded-2xl border border-line bg-surface p-4">
        <h3 className="text-sm font-medium text-ink-soft">{t("settings.conversion")}</h3>

        <label className="block">
          <span className="text-sm">{t("settings.defaultOutputDirectory")}</span>
          <div className="mt-1 flex gap-2">
            <input
              type="text"
              readOnly
              className="flex-1 rounded-lg border border-line bg-bg px-3 py-2 text-sm"
              value={settings.defaultOutputDirectory ?? t("settings.sameAsInput")}
            />
            <button
              type="button"
              onClick={() => void handleChooseOutputDir()}
              className="rounded-lg border border-line bg-bg px-3 py-2 text-sm hover:bg-surface-muted"
            >
              {t("settings.choose")}
            </button>
            {settings.defaultOutputDirectory && (
              <button
                type="button"
                onClick={() => update("defaultOutputDirectory", null)}
                className="rounded-lg border border-line bg-bg px-3 py-2 text-sm hover:bg-surface-muted"
              >
                {t("settings.clear")}
              </button>
            )}
          </div>
        </label>

        <label className="block">
          <span className="text-sm">{t("settings.maxConcurrentTasks")}</span>
          <input
            type="number"
            min={1}
            max={8}
            className="mt-1 w-full rounded-lg border border-line bg-bg px-3 py-2 text-sm"
            value={settings.maxConcurrentTasks}
            onChange={(e) => update("maxConcurrentTasks", Number(e.target.value))}
          />
          <p className="mt-1 text-xs text-ink-faint">{t("settings.restartRequired")}</p>
        </label>

        <label className="block">
          <span className="text-sm">{t("settings.historyLimit")}</span>
          <input
            type="number"
            min={10}
            max={1000}
            step={10}
            className="mt-1 w-full rounded-lg border border-line bg-bg px-3 py-2 text-sm"
            value={settings.historyLimit}
            onChange={(e) => update("historyLimit", Number(e.target.value))}
          />
        </label>

        <label className="block">
          <span className="text-sm">{t("settings.maxHistoryEntries")}</span>
          <input
            type="number"
            min={100}
            max={10000}
            step={100}
            className="mt-1 w-full rounded-lg border border-line bg-bg px-3 py-2 text-sm"
            value={settings.maxHistoryEntries}
            onChange={(e) => update("maxHistoryEntries", Number(e.target.value))}
          />
          <p className="mt-1 text-xs text-ink-faint">{t("settings.maxHistoryHint")}</p>
        </label>

        <div className="pt-2">
          <button
            type="button"
            disabled={clearingHistory}
            onClick={() => void handleClearHistory()}
            className="rounded-lg border border-danger/40 bg-danger-soft px-3 py-2 text-sm font-medium text-danger transition-colors hover:bg-danger/10 disabled:opacity-50"
          >
            {clearingHistory ? t("settings.clearingHistory") : t("settings.clearHistory")}
          </button>
          {historyCleared && (
            <p className="mt-2 text-xs text-emerald-600 dark:text-emerald-400">
              {t("settings.historyCleared")}
            </p>
          )}
        </div>
      </section>

      <section className="space-y-2 rounded-2xl border border-line bg-surface p-4">
        <h3 className="text-sm font-medium text-ink-soft">{t("settings.about")}</h3>
        <div className="flex items-center justify-between text-sm">
          <span>{t("settings.version")}</span>
          <span className="font-mono text-ink-soft">v{appVersion}</span>
        </div>
      </section>

      {error && (
        <div className="rounded-lg border border-red-200 bg-red-50 px-3 py-2 text-sm text-red-600 dark:border-red-900 dark:bg-red-950 dark:text-red-400">
          {error}
        </div>
      )}

      <button
        type="button"
        disabled={saving}
        onClick={() => void handleSave()}
        className="w-full rounded-lg bg-accent px-4 py-2 text-sm font-medium text-accent-ink disabled:opacity-50"
      >
        {saving ? t("settings.saving") : t("settings.save")}
      </button>
    </div>
  );
}
