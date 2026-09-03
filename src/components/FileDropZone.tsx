import { useI18n } from "../i18n";

interface FileDropZoneProps {
  dragging: boolean;
  loading: boolean;
  onClick: () => void;
}

export function FileDropZone({ dragging, loading, onClick }: FileDropZoneProps) {
  const { t } = useI18n();

  return (
    <button
      type="button"
      onClick={onClick}
      disabled={loading}
      className={`group w-full rounded-3xl border-2 border-dashed px-8 py-16 text-center transition-all duration-200 disabled:cursor-wait ${
        dragging
          ? "scale-[1.01] border-accent-strong bg-accent-soft"
          : "border-line-strong bg-surface hover:border-accent-strong hover:bg-accent-soft/50"
      }`}
    >
      <div className="mx-auto mb-6 flex h-20 w-20 items-center justify-center transition-transform duration-200 group-hover:scale-105">
        <img
          src="/moushift-logo.png"
          alt=""
          draggable={false}
          className="h-full w-full rounded-2xl"
        />
      </div>
      <p className="text-lg font-medium">
        {dragging ? t("drop.cta") : t("drop.title")}
      </p>
      <p className="mt-1 text-sm text-ink-soft">{t("drop.hint")}</p>
      <p className="mt-6 text-xs tracking-wide text-ink-faint">{t("drop.supported")}</p>
    </button>
  );
}
