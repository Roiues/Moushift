import { createContext, useCallback, useContext, useEffect, useMemo, useState } from "react";
import type { ReactNode } from "react";
import en from "./en";
import zhCN from "./zh-CN";
import { getSettings } from "../lib/scheduler";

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

function isLang(value: string): value is Lang {
  return value === "en" || value === "zh-CN";
}

export function I18nProvider({ children }: { children: ReactNode }) {
  const [lang, setLangState] = useState<Lang>(() => {
    const saved = localStorage.getItem("moushift.lang");
    return saved === "zh-CN" ? "zh-CN" : "en";
  });

  // Seed from the persisted app settings on startup. Settings wins over
  // localStorage because it is the backend-owned source of truth.
  useEffect(() => {
    getSettings()
      .then((s) => {
        if (isLang(s.language)) {
          setLangState((current) => {
            if (s.language !== current) {
              localStorage.setItem("moushift.lang", s.language);
              return s.language as Lang;
            }
            return current;
          });
        }
      })
      .catch(() => {
        // Settings unavailable — keep the localStorage fallback.
      });
  }, []);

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
