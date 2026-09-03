import { useCallback, useEffect, useState } from "react";
import { getSettings } from "./scheduler";

export type Theme = "light" | "dark";

function systemTheme(): Theme {
  return window.matchMedia("(prefers-color-scheme: dark)").matches
    ? "dark"
    : "light";
}

function applyTheme(theme: Theme) {
  const root = document.documentElement;
  root.classList.toggle("dark", theme === "dark");
  localStorage.setItem("moushift.theme", theme);
}

export function useTheme(): [Theme, () => void] {
  const [theme, setTheme] = useState<Theme>(() => {
    const saved = localStorage.getItem("moushift.theme");
    return saved === "dark" ? "dark" : "light";
  });

  // Seed from the persisted app settings on startup. Settings wins over
  // localStorage because it is the backend-owned source of truth.
  useEffect(() => {
    getSettings()
      .then((s) => {
        const resolved = s.theme === "system" ? systemTheme() : (s.theme as Theme);
        setTheme((current) => {
          if (resolved !== current) {
            applyTheme(resolved);
            return resolved;
          }
          return current;
        });
      })
      .catch(() => {
        // Settings unavailable — keep the localStorage fallback.
      });
  }, []);

  useEffect(() => {
    applyTheme(theme);
  }, [theme]);

  const toggle = useCallback(
    () => setTheme((t) => (t === "light" ? "dark" : "light")),
    [],
  );

  return [theme, toggle];
}
