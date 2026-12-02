import { useEffect } from "react";

import { useChatStore } from "../stores/chatStore";

const THEME_KEY = "rustchat-theme";

export function useTheme() {
  const theme = useChatStore((state) => state.theme);
  const setTheme = useChatStore((state) => state.setTheme);

  useEffect(() => {
    const saved = localStorage.getItem(THEME_KEY);
    if (saved === "dark" || saved === "light" || saved === "system") {
      setTheme(saved);
    }
  }, [setTheme]);

  useEffect(() => {
    const preference = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => {
      const dark = theme === "dark" || (theme === "system" && preference.matches);
      document.documentElement.classList.toggle("dark", dark);
    };
    apply();
    preference.addEventListener("change", apply);
    localStorage.setItem(THEME_KEY, theme);
    return () => preference.removeEventListener("change", apply);
  }, [theme]);

  const cycleTheme = () => {
    const next = theme === "system" ? "dark" : theme === "dark" ? "light" : "system";
    setTheme(next);
  };
  return { theme, cycleTheme };
}
