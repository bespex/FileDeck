// The interface in English or German, as in CodeDeck (D12). Texts stay in English in the code; the
// English text is also the key into the German dictionary (`i18n.de.ts`), so a text not translated
// yet shows in English. Hints from the core arrive the same way: an English key with values.
//
//   t("Delete {n} files?", { n: 3 })                 a text with values
//   <T text="Copy to {target}" target={<b>…</b>} />  a sentence with elements in it
//   plural(3, "file")                                "3 files" / "3 Dateien"

import { createElement, Fragment, type ReactNode } from "react";
import { de, nouns } from "./i18n.de";
import { setSetting, settings } from "./backend";

export type Lang = "en" | "de";
/** What the user chose: a language, or whatever the system speaks. */
export type LangChoice = Lang | "system";

const KEY = "quaideck.lang";

const systemLang = (): Lang =>
  typeof navigator !== "undefined" && navigator.language.toLowerCase().startsWith("de") ? "de" : "en";

function initial(): Lang {
  const saved = typeof localStorage === "undefined" ? null : localStorage.getItem(KEY);
  return saved === "en" || saved === "de" ? saved : systemLang();
}

export let lang: Lang = initial();
export let choice: LangChoice = "system";
/** For dates and numbers; a live binding that follows the language. */
export let LOCALE = lang === "de" ? "de-DE" : "en-GB";

const listeners = new Set<() => void>();

function apply(next: Lang) {
  document.documentElement.lang = next;
  try {
    localStorage.setItem(KEY, next);
  } catch {
    // Without storage the next start begins in the system's language: fine
  }
  if (next === lang) return;
  lang = next;
  LOCALE = next === "de" ? "de-DE" : "en-GB";
  listeners.forEach((l) => l());
}

/** Chooses the language for this machine; the interface draws itself again. */
export function setLang(next: LangChoice) {
  choice = next;
  apply(next === "system" ? systemLang() : next);
  void setSetting("language", next === "system" ? null : next);
}

if (typeof window !== "undefined") {
  void settings()
    .then((s) => {
      choice = s.language ?? "system";
      apply(s.language ?? systemLang());
    })
    .catch(() => {});
}

export function onLang(listener: () => void): () => void {
  listeners.add(listener);
  return () => void listeners.delete(listener);
}

/** Texts asked for in German that the dictionary lacks: `window.missingTranslations()` in the preview. */
const missing = new Set<string>();
if (typeof window !== "undefined") Object.assign(window, { missingTranslations: () => [...missing] });

function lookup(text: string): string {
  if (lang === "en") return text;
  const found = de[text];
  if (found === undefined) missing.add(text);
  return found ?? text;
}

/** The text in the current language, with `{name}` filled in from `values`. */
export function t(text: string, values?: Record<string, string | number>): string {
  const s = lookup(text);
  return values ? s.replace(/\{(\w+)\}/g, (m, k: string) => (k in values ? String(values[k]) : m)) : s;
}

/** A translated sentence with elements in it: every `{name}` is replaced by the prop of that name. */
export function T({ text, ...parts }: { text: string } & Record<string, ReactNode>): ReactNode {
  const pieces = lookup(text).split(/\{(\w+)\}/);
  return createElement(
    Fragment,
    null,
    ...pieces.map((piece, i) => (i % 2 === 1 ? createElement(Fragment, { key: i }, piece in parts ? parts[piece] : `{${piece}}`) : piece)),
  );
}

/** A key as written on the keyboard of the language: "Strg", "Entf" in German (D14). */
export function keyLabel(keys: string): string {
  return lang === "de" ? keys.replace(/\bCtrl\b/g, "Strg").replace(/\bDel\b/g, "Entf") : keys;
}

/** A count with its noun: `plural(1, "file")` is "1 file", in German "1 Datei". */
export function plural(n: number, one: string, many = `${one}s`): string {
  if (lang === "de") {
    const forms = nouns[one];
    if (forms) return `${n} ${n === 1 ? forms[0] : forms[1]}`;
    missing.add(`noun: ${one}`);
  }
  return `${n} ${n === 1 ? one : many}`;
}
