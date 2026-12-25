import { language, t } from "./i18n";
import type { Track } from "./mpv";

/** A language in the user's own language. */
export function languageName(code: string): string | undefined {
  try {
    const name = new Intl.DisplayNames([language], { type: "language", fallback: "none" }).of(code);
    // "und" is what files call an unknown language.
    return code === "und" ? undefined : name;
  } catch {
    // Not a language code at all, so it is shown as it is.
    return code;
  }
}

/** Names to pick a track by: language and title, or a number when it has neither. */
export function trackLabels(tracks: Track[]): { value: number; label: string }[] {
  const names = tracks.map(
    ({ lang, title }) => [lang && languageName(lang), title].filter(Boolean).join(", ") || null,
  );
  return tracks.map(({ id }, index) => {
    const name = names[index];
    if (!name) return { value: id, label: t("player.track", { number: index + 1 }) };
    if (names.indexOf(name) === names.lastIndexOf(name)) return { value: id, label: name };
    return { value: id, label: `${name} (${names.slice(0, index + 1).filter((other) => other === name).length})` };
  });
}
