import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

type Theme = { dark: boolean; accent: string; accentLight1: string; accentLight2: string; accentDark1: string };

/** Mirror Windows' light/dark mode and accent colour onto the page; App.css builds every colour from these. */
function apply(t: Theme | null) {
  if (!t) return;
  const root = document.documentElement;
  root.dataset.theme = t.dark ? "dark" : "light";
  root.style.setProperty("--accent-base", t.accent);
  root.style.setProperty("--accent-light1", t.accentLight1);
  root.style.setProperty("--accent-light2", t.accentLight2);
  root.style.setProperty("--accent-dark1", t.accentDark1);
}

export function followTheme() {
  invoke<Theme | null>("theme_get").then(apply);
  listen<Theme>("theme", (e) => apply(e.payload));
}
