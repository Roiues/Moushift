import { createContext, useCallback, useContext, useMemo, useState } from "react";
import type { ReactNode } from "react";
import en from "./en";
import zhCN from "./zh-CN";

const messages = { en, "zh-CN": zhCN } as const;
export type Lang = keyof typeof messages;

interface I18nValue {
  lang: Lang;
  setLang: (lang: Lang) => void;
  /** Look up a key; falls back to `fallback` then the key itself. */
  t: (key: string, fallback?: string) => string;
}

const I18nContext = createContext<I18nValue>({
  lang: "en",
  setLang: () => {},
  t: (key) => key,
});

export function I18nProvider({ children }: { children: ReactNode }) {
  const [lang, setLangState] = useState<Lang>(() => {
    const saved = localStorage.getItem("moushift.lang");
    return saved === "zh-CN" ? "zh-CN" : "en";
  });

  const setLang = useCallback((next: Lang) => {
    setLangState(next);
    localStorage.setItem("moushift.lang", next);
  }, []);

  const t = useCallback(
    (key: string, fallback?: string) => {
      const table = messages[lang] as Record<string, string>;
      return table[key] ?? fallback ?? key;
    },
    [lang],
  );

  const value = useMemo(() => ({ lang, setLang, t }), [lang, setLang, t]);

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n() {
  return useContext(I18nContext);
}
