// Sizes and dates as a file list shows them: short, in the user's language.

import { LOCALE, t } from "./i18n";

const UNITS = ["B", "KB", "MB", "GB", "TB"] as const;

/** A size split for the size column: the number, its unit and the unit's step (0 = B … 4 = TB), so the
 *  units can line up and bigger steps can stand out (D46). */
export function sizeParts(bytes: number, estimated = false): { number: string; unit: string; step: number } {
  let value = bytes;
  let step = 0;
  while (value >= 1000 && step < UNITS.length - 1) {
    value /= 1000;
    step++;
  }
  const digits = step === 0 || value >= 100 ? 0 : 1;
  const number = value.toLocaleString(LOCALE, { maximumFractionDigits: digits, minimumFractionDigits: digits });
  return { number: estimated ? `≈ ${number}` : number, unit: UNITS[step], step };
}

export function formatSize(bytes: number | null, estimated = false): string {
  if (bytes === null) return "—";
  const { number, unit } = sizeParts(bytes, estimated);
  return `${number} ${unit}`;
}

/** The exact size in bytes, for tooltips: "3.412.998 bytes". */
export const exactBytes = (bytes: number) => (bytes === 1 ? t("1 byte") : t("{n} bytes", { n: bytes.toLocaleString(LOCALE) }));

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
