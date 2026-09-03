import { useI18n } from "../i18n";
import type { Lang } from "../i18n";
import { IconButton } from "./Button";
import { MoonIcon, SettingsIcon, SunIcon } from "./icons";
import type { Theme } from "../lib/theme";

interface HeaderProps {
  theme: Theme;
  lang: Lang;
  onToggleTheme: () => void;
  onToggleLang: () => void;
  onOpenSettings: () => void;
}

export function Header({ theme, lang, onToggleTheme, onToggleLang, onOpenSettings }: HeaderProps) {
  const { t } = useI18n();

  return (
    <header className="flex h-16 shrink-0 items-center justify-between border-b border-line bg-surface/70 px-6 backdrop-blur">
      <div className="flex items-center gap-3">
        <img
          src="/moushift-logo.png"
          alt="Moushift"
          className="h-9 w-9 shrink-0 rounded-xl"
          draggable={false}
        />
        <div className="leading-tight">
          <h1 className="text-[17px] font-semibold tracking-tight">Moushift</h1>
          <p className="text-xs text-ink-soft">{t("app.tagline")}</p>
        </div>
      </div>

      <div className="flex items-center gap-1">
        <IconButton title={t("header.language")} onClick={onToggleLang}>
          <span className="text-xs font-semibold">{lang === "zh-CN" ? "EN" : "中"}</span>
        </IconButton>
        <IconButton title={t("header.theme")} onClick={onToggleTheme}>
          {theme === "dark" ? <SunIcon /> : <MoonIcon />}
        </IconButton>
        <IconButton title={t("header.settings")} onClick={onOpenSettings}>
          <SettingsIcon />
        </IconButton>
      </div>
    </header>
  );
}
