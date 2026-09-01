import { useEffect, useState } from "react";
import { I18nProvider, useI18n } from "./i18n";
import { useTheme } from "./lib/theme";
import { useFileSelection } from "./hooks/useFileSelection";
import { Header } from "./components/Header";
import { FileDropZone } from "./components/FileDropZone";
import { SelectedFileCard } from "./components/SelectedFileCard";
import { ConversionPanel } from "./components/ConversionPanel";
import { Notice } from "./components/Notice";
import { ErrorBox } from "./components/ErrorBox";
import { PdfTools } from "./components/PdfTools";
import { SpinnerIcon } from "./components/icons";

type View = "convert" | "pdf-tools";

function Shell() {
  const { lang, setLang, t } = useI18n();
  const [theme, toggleTheme] = useTheme();
  const [view, setView] = useState<View>("convert");
  const selection = useFileSelection(view === "convert");

  useEffect(() => {
    document.documentElement.lang = lang === "zh-CN" ? "zh-CN" : "en";
  }, [lang]);

  const hasUnsupportedFile = selection.file !== null && !selection.file.isSupported;

  return (
    <div className="flex h-screen flex-col bg-bg text-ink">
      <Header
        theme={theme}
        lang={lang}
        onToggleTheme={toggleTheme}
        onToggleLang={() => setLang(lang === "en" ? "zh-CN" : "en")}
      />

      <nav className="flex shrink-0 items-center justify-center gap-1 border-b border-line bg-surface/50 px-6 py-2">
        <button
          type="button"
          onClick={() => setView("convert")}
          className={`h-8 rounded-full px-4 text-sm font-medium transition-colors ${
            view === "convert"
              ? "bg-accent text-accent-ink"
              : "text-ink-soft hover:bg-surface-muted hover:text-ink"
          }`}
        >
          {t("nav.convert")}
        </button>
        <button
          type="button"
          onClick={() => setView("pdf-tools")}
          className={`h-8 rounded-full px-4 text-sm font-medium transition-colors ${
            view === "pdf-tools"
              ? "bg-accent text-accent-ink"
              : "text-ink-soft hover:bg-surface-muted hover:text-ink"
          }`}
        >
          {t("nav.pdfTools")}
        </button>
      </nav>

      <main className="mx-auto w-full max-w-xl flex-1 overflow-y-auto px-6 py-8">
        {view === "pdf-tools" ? (
          <PdfTools />
        ) : !selection.file ? (
          <FileDropZone
            dragging={selection.dragging}
            loading={selection.loading}
            onClick={() => void selection.onPickClick()}
          />
        ) : (
          <div className="space-y-4">
            {selection.loading ? (
              <div className="flex items-center justify-center gap-2 rounded-2xl border border-line bg-surface py-10 text-sm text-ink-soft">
                <SpinnerIcon className="h-4 w-4 text-accent-strong" />
                <span>{selection.file.name}</span>
              </div>
            ) : (
              <>
                <SelectedFileCard file={selection.file} onClear={selection.clear} />

                {selection.multiNotice && (
                  <p className="px-1 text-xs text-ink-faint">{t("notice.singleFile")}</p>
                )}

                {selection.errorInfo && <ErrorBox error={selection.errorInfo} />}

                {hasUnsupportedFile ? (
                  <Notice
                    kind={
                      selection.file.category === "unknown"
                        ? "unsupported"
                        : "comingSoon"
                    }
                  />
                ) : (
                  <ConversionPanel file={selection.file} formats={selection.formats} />
                )}
              </>
            )}
          </div>
        )}
      </main>
    </div>
  );
}

export default function App() {
  return (
    <I18nProvider>
      <Shell />
    </I18nProvider>
  );
}
