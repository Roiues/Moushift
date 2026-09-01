import { useCallback, useRef, useState } from "react";
import { useI18n } from "../i18n";
import type {
  AppErrorInfo,
  DetectedFile,
  PdfToolResult,
  TaskStatus,
} from "../types/conversion";
import {
  createPdfFromImages,
  extractPages,
  inspectFile,
  mergePdfs,
  pickFile,
  rotatePdf,
  splitPdf,
} from "../lib/tauri";
import { formatBytes } from "../lib/format";
import { useFileList } from "../hooks/useFileList";
import { FileList } from "./FileList";
import { SelectedFileCard } from "./SelectedFileCard";
import { Button } from "./Button";
import { ConversionProgress } from "./ConversionProgress";
import {
  AlertIcon,
  CheckIcon,
  FolderIcon,
  RefreshIcon,
  SpinnerIcon,
} from "./icons";
import { revealItemInDir } from "@tauri-apps/plugin-opener";

type ToolMode = "images-to-pdf" | "merge" | "split" | "extract" | "rotate";

const MODES: { id: ToolMode; key: string }[] = [
  { id: "images-to-pdf", key: "pdfTools.imagesToPdf" },
  { id: "merge", key: "pdfTools.merge" },
  { id: "split", key: "pdfTools.split" },
  { id: "extract", key: "pdfTools.extract" },
  { id: "rotate", key: "pdfTools.rotate" },
];

function useToolRun() {
  const [status, setStatus] = useState<TaskStatus>("idle");
  const [result, setResult] = useState<PdfToolResult | null>(null);
  const [errorInfo, setErrorInfo] = useState<AppErrorInfo | null>(null);

  const run = useCallback(async (fn: () => Promise<PdfToolResult>) => {
    setStatus("converting");
    setResult(null);
    setErrorInfo(null);
    try {
      const r = await fn();
      setResult(r);
      setStatus("success");
    } catch (e) {
      const err = e as { code?: string; message?: string };
      setErrorInfo({
        code: err.code ?? "pdfCreateFailed",
        message: err.message ?? "The operation failed.",
      });
      setStatus("failed");
    }
  }, []);

  const reset = useCallback(() => {
    setStatus("idle");
    setResult(null);
    setErrorInfo(null);
  }, []);

  return { status, result, errorInfo, run, reset };
}

function ToolResultCard({
  result,
  onAgain,
}: {
  result: PdfToolResult;
  onAgain: () => void;
}) {
  const { t } = useI18n();
  const outputs = result.outputPaths?.length ? result.outputPaths : [result.outputPath];
  const multi = outputs.length > 1;

  return (
    <div className="rounded-2xl border border-line bg-surface p-5">
      <div className="flex items-center gap-2.5">
        <span className="grid h-7 w-7 place-items-center rounded-full bg-success-soft text-success">
          <CheckIcon className="h-4 w-4" />
        </span>
        <p className="text-sm font-medium">{t("result.success")}</p>
        <span className="ml-auto text-xs text-ink-faint">
          {multi ? `${outputs.length} ${t("pdfTools.fileCount")} · ` : ""}
          {formatBytes(result.sizeBytes)}
        </span>
      </div>
      <div className="mt-3 space-y-1.5">
        {outputs.slice(0, 6).map((path) => (
          <p
            key={path}
            className="truncate rounded-lg bg-surface-muted px-3 py-2 font-mono text-xs text-ink-soft"
            title={path}
          >
            {path}
          </p>
        ))}
        {outputs.length > 6 && (
          <p className="px-3 text-xs text-ink-faint">
            +{outputs.length - 6} {t("pdfTools.fileCount")}
          </p>
        )}
      </div>
      <div className="mt-4 flex flex-wrap gap-2">
        <Button
          variant="secondary"
          onClick={() => void revealItemInDir(result.outputPath)}
        >
          <FolderIcon className="h-4 w-4" />
          {t("result.openFolder")}
        </Button>
        <Button variant="ghost" onClick={onAgain}>
          <RefreshIcon className="h-4 w-4" />
          {t("result.convertAgain")}
        </Button>
      </div>
    </div>
  );
}

function ToolError({ error }: { error: AppErrorInfo }) {
  const { t } = useI18n();
  const localized = t(`error.${error.code}`, error.message);
  return (
    <div className="flex items-start gap-3 rounded-2xl border border-danger/30 bg-danger-soft p-4">
      <AlertIcon className="mt-0.5 h-4 w-4 shrink-0 text-danger" />
      <p className="text-sm text-ink-soft">{localized}</p>
    </div>
  );
}

interface RunButtonProps {
  label: string;
  disabled: boolean;
  busy: boolean;
  onClick: () => void;
}

function RunButton({ label, disabled, busy, onClick }: RunButtonProps) {
  return (
    <Button className="mt-4 w-full" disabled={disabled || busy} onClick={onClick}>
      {busy ? <SpinnerIcon className="h-4 w-4" /> : null}
      {label}
    </Button>
  );
}

function SinglePdfPicker({
  file,
  onPicked,
  onClear,
}: {
  file: DetectedFile | null;
  onPicked: (file: DetectedFile) => void;
  onClear: () => void;
}) {
  const { t } = useI18n();
  const [error, setError] = useState<string | null>(null);
  const busy = useRef(false);

  const pick = useCallback(async () => {
    if (busy.current) return;
    busy.current = true;
    try {
      const path = await pickFile();
      if (!path) return;
      try {
        const detected = await inspectFile(path);
        if (detected.category !== "pdf") {
          setError(t("pdfTools.invalidFile"));
          return;
        }
        setError(null);
        onPicked(detected);
      } catch {
        setError(t("error.invalidPdf"));
      }
    } finally {
      busy.current = false;
    }
  }, [onPicked, t]);

  if (!file) {
    return (
      <div className="space-y-2">
        <button
          type="button"
          onClick={() => void pick()}
          className="w-full rounded-2xl border-2 border-dashed px-6 py-10 text-center transition-colors hover:border-accent-strong hover:bg-accent-soft/50"
        >
          <p className="text-sm text-ink-soft">{t("pdfTools.choosePdf")}</p>
        </button>
        {error && (
          <p className="px-1 text-xs text-danger">{error}</p>
        )}
      </div>
    );
  }
  return <SelectedFileCard file={file} onClear={onClear} />;
}

function Panel({
  active,
  children,
}: {
  active: boolean;
  children: React.ReactNode;
}) {
  return (
    <div hidden={!active} className="space-y-4">
      {children}
    </div>
  );
}

export function PdfTools() {
  const { t } = useI18n();
  const [mode, setMode] = useState<ToolMode>("images-to-pdf");

  const images = useFileList("image");
  const merge = useFileList("pdf");

  const [splitFile, setSplitFile] = useState<DetectedFile | null>(null);
  const [splitMode, setSplitMode] = useState<"every-page" | "range">("every-page");
  const [splitRange, setSplitRange] = useState("");
  const splitRun = useToolRun();

  const [extractFile, setExtractFile] = useState<DetectedFile | null>(null);
  const [extractRange, setExtractRange] = useState("");
  const extractRun = useToolRun();

  const [rotateFile, setRotateFile] = useState<DetectedFile | null>(null);
  const [rotateAngle, setRotateAngle] = useState<90 | 180 | 270>(90);
  const [rotateTargetAll, setRotateTargetAll] = useState(true);
  const [rotateRange, setRotateRange] = useState("");
  const rotateRun = useToolRun();

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center gap-2">
        {MODES.map((m) => (
          <button
            key={m.id}
            type="button"
            onClick={() => setMode(m.id)}
            className={`h-9 rounded-full px-4 text-sm font-medium transition-colors ${
              mode === m.id
                ? "bg-accent text-accent-ink"
                : "bg-surface text-ink-soft hover:bg-surface-muted hover:text-ink"
            }`}
          >
            {t(m.key)}
          </button>
        ))}
      </div>

      <Panel active={mode === "images-to-pdf"}>
        <ImagesToPdfPanel images={images} />
      </Panel>

      <Panel active={mode === "merge"}>
        <MergePanel merge={merge} />
      </Panel>

      <Panel active={mode === "split"}>
        <div className="rounded-2xl border border-line bg-surface p-5 shadow-sm shadow-black/[0.02]">
          <SinglePdfPicker
            file={splitFile}
            onPicked={setSplitFile}
            onClear={() => setSplitFile(null)}
          />

          {splitFile && splitRun.status === "idle" && (
            <div className="mt-4 space-y-3">
              <div className="flex gap-2">
                {(
                  [
                    ["every-page", t("pdfTools.splitEveryPage")],
                    ["range", t("pdfTools.splitRange")],
                  ] as const
                ).map(([value, label]) => (
                  <button
                    key={value}
                    type="button"
                    onClick={() => setSplitMode(value)}
                    className={`h-9 rounded-full px-4 text-sm font-medium transition-colors ${
                      splitMode === value
                        ? "bg-accent text-accent-ink"
                        : "bg-surface-muted text-ink-soft hover:text-ink"
                    }`}
                  >
                    {label}
                  </button>
                ))}
              </div>

              {splitMode === "range" && (
                <input
                  type="text"
                  value={splitRange}
                  onChange={(e) => setSplitRange(e.target.value)}
                  placeholder={t("pdfTools.rangePlaceholder")}
                  spellCheck={false}
                  className="h-10 w-full rounded-xl border border-line bg-surface px-3 text-sm text-ink outline-none transition-colors placeholder:text-ink-faint hover:border-line-strong focus:border-accent-strong focus:ring-2 focus:ring-accent/40"
                />
              )}
            </div>
          )}

          <RunButton
            label={t("pdfTools.splitPdf")}
            disabled={!splitFile || (splitMode === "range" && !splitRange.trim())}
            busy={splitRun.status === "converting"}
            onClick={() => {
              if (!splitFile) return;
              void splitRun.run(() =>
                splitPdf(
                  splitFile.path,
                  splitMode,
                  splitMode === "range" ? splitRange : undefined,
                ),
              );
            }}
          />

          {splitRun.status === "converting" && <ConversionProgress />}
          {splitRun.status === "success" && splitRun.result && (
            <ToolResultCard result={splitRun.result} onAgain={splitRun.reset} />
          )}
          {splitRun.status === "failed" && splitRun.errorInfo && (
            <ToolError error={splitRun.errorInfo} />
          )}
        </div>
      </Panel>

      <Panel active={mode === "extract"}>
        <div className="rounded-2xl border border-line bg-surface p-5 shadow-sm shadow-black/[0.02]">
          <SinglePdfPicker
            file={extractFile}
            onPicked={setExtractFile}
            onClear={() => setExtractFile(null)}
          />

          {extractFile && extractRun.status === "idle" && (
            <input
              type="text"
              value={extractRange}
              onChange={(e) => setExtractRange(e.target.value)}
              placeholder={t("pdf.pageRangePlaceholder")}
              spellCheck={false}
              className="mt-4 h-10 w-full rounded-xl border border-line bg-surface px-3 text-sm text-ink outline-none transition-colors placeholder:text-ink-faint hover:border-line-strong focus:border-accent-strong focus:ring-2 focus:ring-accent/40"
            />
          )}

          <RunButton
            label={t("pdfTools.extractPages")}
            disabled={!extractFile || !extractRange.trim()}
            busy={extractRun.status === "converting"}
            onClick={() => {
              if (!extractFile) return;
              void extractRun.run(() => extractPages(extractFile.path, extractRange));
            }}
          />

          {extractRun.status === "converting" && <ConversionProgress />}
          {extractRun.status === "success" && extractRun.result && (
            <ToolResultCard result={extractRun.result} onAgain={extractRun.reset} />
          )}
          {extractRun.status === "failed" && extractRun.errorInfo && (
            <ToolError error={extractRun.errorInfo} />
          )}
        </div>
      </Panel>

      <Panel active={mode === "rotate"}>
        <div className="rounded-2xl border border-line bg-surface p-5 shadow-sm shadow-black/[0.02]">
          <SinglePdfPicker
            file={rotateFile}
            onPicked={setRotateFile}
            onClear={() => setRotateFile(null)}
          />

          {rotateFile && rotateRun.status === "idle" && (
            <div className="mt-4 space-y-3">
              <div className="flex items-center gap-3">
                <span className="shrink-0 text-sm text-ink-soft">
                  {t("pdfTools.angle")}
                </span>
                <div className="flex gap-2">
                  {([90, 180, 270] as const).map((a) => (
                    <button
                      key={a}
                      type="button"
                      onClick={() => setRotateAngle(a)}
                      className={`h-9 rounded-full px-4 text-sm font-medium transition-colors ${
                        rotateAngle === a
                          ? "bg-accent text-accent-ink"
                          : "bg-surface-muted text-ink-soft hover:text-ink"
                      }`}
                    >
                      {t(`pdfTools.angle${a}`)}
                    </button>
                  ))}
                </div>
              </div>

              <div className="flex items-center gap-3">
                <span className="shrink-0 text-sm text-ink-soft">
                  {t("pdfTools.rotateTarget")}
                </span>
                <div className="flex flex-1 gap-2">
                  <button
                    type="button"
                    onClick={() => setRotateTargetAll(true)}
                    className={`h-9 rounded-full px-4 text-sm font-medium transition-colors ${
                      rotateTargetAll
                        ? "bg-accent text-accent-ink"
                        : "bg-surface-muted text-ink-soft hover:text-ink"
                    }`}
                  >
                    {t("pdfTools.allPages")}
                  </button>
                  <input
                    type="text"
                    value={rotateRange}
                    onChange={(e) => {
                      setRotateRange(e.target.value);
                      if (e.target.value.trim()) setRotateTargetAll(false);
                    }}
                    placeholder={t("pdf.pageRangePlaceholder")}
                    spellCheck={false}
                    className="h-9 min-w-0 flex-1 rounded-xl border border-line bg-surface px-3 text-sm text-ink outline-none transition-colors placeholder:text-ink-faint hover:border-line-strong focus:border-accent-strong focus:ring-2 focus:ring-accent/40"
                  />
                </div>
              </div>
            </div>
          )}

          <RunButton
            label={t("pdfTools.rotatePages")}
            disabled={!rotateFile}
            busy={rotateRun.status === "converting"}
            onClick={() => {
              if (!rotateFile) return;
              const target = rotateTargetAll ? "all" : rotateRange;
              void rotateRun.run(() => rotatePdf(rotateFile.path, rotateAngle, target));
            }}
          />

          {rotateRun.status === "converting" && <ConversionProgress />}
          {rotateRun.status === "success" && rotateRun.result && (
            <ToolResultCard result={rotateRun.result} onAgain={rotateRun.reset} />
          )}
          {rotateRun.status === "failed" && rotateRun.errorInfo && (
            <ToolError error={rotateRun.errorInfo} />
          )}
        </div>
      </Panel>
    </div>
  );
}

function ImagesToPdfPanel({ images }: { images: ReturnType<typeof useFileList> }) {
  const { t } = useI18n();
  const run = useToolRun();

  return (
    <div className="rounded-2xl border border-line bg-surface p-5 shadow-sm shadow-black/[0.02]">
      <p className="mb-3 text-sm text-ink-soft">{t("pdfTools.onePagePerImage")}</p>
      <FileList
        items={images.items}
        dragging={images.dragging}
        loading={images.loading}
        onPick={images.pick}
        onRemove={images.remove}
        onClear={images.clear}
        onMove={images.move}
      />

      {images.invalidCount > 0 && (
        <p className="mt-3 px-1 text-xs text-danger">{t("pdfTools.invalidFile")}</p>
      )}

      <RunButton
        label={t("pdfTools.createPdf")}
        disabled={images.validCount === 0}
        busy={run.status === "converting"}
        onClick={() => {
          if (images.validCount === 0) return;
          void run.run(() => createPdfFromImages(images.validPaths));
        }}
      />

      {run.status === "converting" && <ConversionProgress />}
      {run.status === "success" && run.result && (
        <ToolResultCard result={run.result} onAgain={run.reset} />
      )}
      {run.status === "failed" && run.errorInfo && (
        <ToolError error={run.errorInfo} />
      )}
    </div>
  );
}

function MergePanel({ merge }: { merge: ReturnType<typeof useFileList> }) {
  const { t } = useI18n();
  const run = useToolRun();

  return (
    <div className="rounded-2xl border border-line bg-surface p-5 shadow-sm shadow-black/[0.02]">
      <p className="mb-3 text-sm text-ink-soft">{t("pdfTools.mergeOrder")}</p>
      <FileList
        items={merge.items}
        dragging={merge.dragging}
        loading={merge.loading}
        onPick={merge.pick}
        onRemove={merge.remove}
        onClear={merge.clear}
        onMove={merge.move}
      />

      {merge.invalidCount > 0 && (
        <p className="mt-3 px-1 text-xs text-danger">{t("pdfTools.invalidFile")}</p>
      )}

      <RunButton
        label={t("pdfTools.mergePdfs")}
        disabled={merge.validCount < 2}
        busy={run.status === "converting"}
        onClick={() => {
          if (merge.validCount < 2) return;
          void run.run(() => mergePdfs(merge.validPaths));
        }}
      />

      {run.status === "converting" && <ConversionProgress />}
      {run.status === "success" && run.result && (
        <ToolResultCard result={run.result} onAgain={run.reset} />
      )}
      {run.status === "failed" && run.errorInfo && (
        <ToolError error={run.errorInfo} />
      )}
    </div>
  );
}
