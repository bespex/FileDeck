// Sizes and dates as a file list shows them: short, in the user's language.

import { LOCALE, t } from "./i18n";

export function formatSize(bytes: number | null, estimated = false): string {
  if (bytes === null) return "—";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1000 && unit < units.length - 1) {
    value /= 1000;
    unit++;
  }
  const digits = unit === 0 || value >= 100 ? 0 : 1;
  const text = `${value.toLocaleString(LOCALE, { maximumFractionDigits: digits, minimumFractionDigits: digits })} ${units[unit]}`;
  return estimated ? `≈ ${text}` : text;
}

/** Today: the time; this year: day and month; else the full date. */
export function formatDate(iso: string | null): string {
  if (!iso) return "—";
  const d = new Date(iso);
  const today = new Date();
  if (d.toDateString() === today.toDateString()) return `${t("today")} ${d.toLocaleTimeString(LOCALE, { hour: "2-digit", minute: "2-digit" })}`;
  if (d.getFullYear() === today.getFullYear()) return d.toLocaleDateString(LOCALE, { day: "numeric", month: "short" });
  return d.toLocaleDateString(LOCALE, { day: "2-digit", month: "2-digit", year: "numeric" });
}

/** A long path shortened in the middle: "/srv/…/backups/2026" (docs/gestaltung.md, rule 3). */
export function shortPath(path: string, max = 42): string {
  if (path.length <= max) return path;
  const parts = path.split("/");
  const last = parts.slice(-2).join("/");
  return `${parts.slice(0, 2).join("/")}/…/${last}`.slice(-max);
}
