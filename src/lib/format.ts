import { language } from "./i18n";

/** A stored RFC 3339 time as the user reads dates. */
export function formatDateTime(iso: string): string {
  return new Intl.DateTimeFormat(language, { dateStyle: "medium", timeStyle: "short" }).format(new Date(iso));
}

/** Minutes as `2h 49m`. Empty when unknown. */
export function formatRuntime(minutes: number | null): string {
  if (!minutes) return "";
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  return [hours && `${hours}${language === "id" ? "j" : "h"}`, rest && `${rest}m`].filter(Boolean).join(" ");
}

/** Bytes as Windows counts them: 1 KB is 1024 bytes. */
export function formatSize(bytes: number): string {
  const units = ["B", "KB", "MB", "GB", "TB"];
  let unit = 0;
  while (bytes >= 1024 && unit < units.length - 1) {
    bytes /= 1024;
    unit++;
  }
  return `${unit ? bytes.toFixed(1) : bytes} ${units[unit]}`;
}

/** Seconds as `1:02:05`, or `1:05` under an hour. */
export function formatClock(seconds: number): string {
  const two = (n: number) => String(n).padStart(2, "0");
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  const s = Math.floor(seconds % 60);
  return h ? `${h}:${two(m)}:${two(s)}` : `${m}:${two(s)}`;
}
