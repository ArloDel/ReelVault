import { language } from "./i18n";

/** A stored RFC 3339 time as the user reads dates. */
export function formatDateTime(iso: string): string {
  return new Intl.DateTimeFormat(language, { dateStyle: "medium", timeStyle: "short" }).format(new Date(iso));
}
