import { getCurrentWindow } from "@tauri-apps/api/window";
import type { Settings } from "./api";
import { setLanguage } from "./i18n";

/** Colours of the page and of the window's title bar. */
export function applyTheme(theme: Settings["theme"]) {
  document.documentElement.classList.toggle("dark", theme === "dark");
  // Only the title bar is lost when Windows refuses.
  getCurrentWindow().setTheme(theme).catch(() => {});
}

/** Sets the app up before anything is on screen. */
export function applyAtStart({ language, theme, landingPage }: Settings) {
  setLanguage(language);
  applyTheme(theme);
  // Only a fresh start is at the root. A reload stays on its page.
  if (location.pathname === "/" && landingPage !== "home") history.replaceState(null, "", `/${landingPage}`);
}
