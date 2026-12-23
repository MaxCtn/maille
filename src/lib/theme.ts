// Apparence : claire, sombre, ou celle de l'ordinateur (par défaut).
import { useState } from "react";

export type Theme = "auto" | "clair" | "sombre";
const CLE = "maille.theme";

export function appliquerTheme(): Theme {
  const page = document.documentElement;
  page.classList.add("sans-transition");
  requestAnimationFrame(() => requestAnimationFrame(() => page.classList.remove("sans-transition")));
  const t = localStorage.getItem(CLE);
  if (t === "clair" || t === "sombre") {
    page.dataset.theme = t;
    return t;
  }
  delete page.dataset.theme;
  return "auto";
}

export function useTheme() {
  const [theme, setTheme] = useState<Theme>(appliquerTheme);
  return [
    theme,
    (t: Theme) => {
      if (t === "auto") localStorage.removeItem(CLE);
      else localStorage.setItem(CLE, t);
      setTheme(appliquerTheme());
    },
  ] as const;
}
