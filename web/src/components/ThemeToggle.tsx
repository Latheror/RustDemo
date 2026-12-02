import { Laptop, Moon, Sun } from "lucide-react";

import { useTheme } from "../hooks/useTheme";

const icons = { system: Laptop, light: Sun, dark: Moon };
const labels = {
  system: "Theme: system preference",
  light: "Theme: light",
  dark: "Theme: dark",
};

export function ThemeToggle() {
  const { theme, cycleTheme } = useTheme();
  const Icon = icons[theme];
  return (
    <button
      aria-label={labels[theme]}
      className="icon-button"
      onClick={cycleTheme}
      title={`${labels[theme]} — click to change`}
      type="button"
    >
      <Icon aria-hidden="true" size={16} />
    </button>
  );
}
