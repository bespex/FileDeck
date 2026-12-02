import { createElement, useEffect, useRef, useState } from "react";
import { setSetting, settings } from "../backend";
import { X } from "lucide-react";
import "@bespex/themes/appearance";
import type { Appearance } from "@bespex/themes";
import { useStore } from "../state/store";
import { keybarStore } from "../state/ui";
import { choice, lang, setLang, t, type LangChoice } from "../i18n";
import { AXES_USED, setAppearance, useAppearance } from "../theme";

/** The kit's picker, `<sx-appearance>`: a custom element, so made with createElement. */
function AppearancePicker() {
  const ref = useRef<HTMLElement & { value: Appearance }>(null);
  const appearance = useAppearance();
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    el.value = appearance;
    const changed = (e: Event) => setAppearance((e as CustomEvent<Appearance>).detail);
    el.addEventListener("change", changed);
    return () => el.removeEventListener("change", changed);
  }, [appearance]);
  return createElement("sx-appearance", { ref, lang, axes: AXES_USED.join(" ") });
}

/** The terminal for "Open terminal here" (D28); saved when the field is left. */
function TerminalSetting() {
  const [value, setValue] = useState("");
  useEffect(() => {
    void settings().then((s) => setValue(s.terminal ?? "")).catch(() => {});
  }, []);
  return (
    <div>
      <h3 className="mb-2 text-[11px] font-semibold tracking-wider text-ink-3 uppercase">{t("Terminal")}</h3>
      <input
        value={value}
        aria-label={t("Terminal")}
        placeholder="x-terminal-emulator"
        spellCheck={false}
        onChange={(e) => setValue(e.target.value)}
        onBlur={() => void setSetting("terminal", value.trim() || null)}
        className="w-full rounded-sx-m border border-line bg-field px-2 py-1.5 font-mono text-[13px] text-ink outline-none focus:border-accent"
      />
      <p className="mt-1 text-xs text-ink-3">{t("Program for “Open terminal here”. Empty: $TERMINAL, else the first one found.")}</p>
    </div>
  );
}

/** The key bar under the Deck (D35). */
function KeyBarSetting() {
  const on = useStore(keybarStore);
  return (
    <label className="flex items-center gap-2 text-sm text-ink-2">
      <input
        type="checkbox"
        checked={on}
        onChange={(e) => {
          keybarStore.set(e.target.checked);
          void setSetting("keybar", e.target.checked);
        }}
      />
      {t("Show the key bar under the files")}
    </label>
  );
}

/**
 * Settings as a floating panel over the Deck (docs/gestaltung.md, rule 5: rarely needed, so floating).
 * Esc closes it.
 */
export function Settings({ onClose }: { onClose: () => void }) {
  useEffect(() => {
    const key = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [onClose]);
  const languages: [LangChoice, string][] = [
    ["system", t("As the system")],
    ["en", "English"],
    ["de", "Deutsch"],
  ];
  return (
    <div role="dialog" aria-modal="true" aria-label={t("Settings")} className="absolute inset-0 z-20 flex justify-center bg-black/20 pt-12" onClick={onClose}>
      <section
        className="flex max-h-[85vh] w-[560px] max-w-[calc(100%-2rem)] flex-col overflow-hidden rounded-sx-l border border-overlay-line bg-overlay fd-float"
        onClick={(e) => e.stopPropagation()}
      >
        <header className="flex items-center justify-between border-b border-overlay-line px-4 py-3">
          <h2 className="text-sm font-semibold text-ink">{t("Settings")}</h2>
          <button type="button" onClick={onClose} aria-label={t("Close")} title={t("Close")} className="rounded-sx-m p-1 text-ink-2 hover:bg-overlay-hover hover:text-ink">
            <X size={16} aria-hidden />
          </button>
        </header>
        <div className="space-y-6 overflow-y-auto p-4">
          <div>
            <h3 className="mb-2 text-[11px] font-semibold tracking-wider text-ink-3 uppercase">{t("Language")}</h3>
            <div className="flex gap-1" role="radiogroup" aria-label={t("Language")}>
              {languages.map(([value, label]) => (
                <button
                  key={value}
                  type="button"
                  role="radio"
                  aria-checked={choice === value}
                  onClick={() => setLang(value)}
                  className={`rounded-sx-m border px-3 py-1.5 text-sm ${choice === value ? "border-accent bg-accent-soft text-ink" : "border-line text-ink-2 hover:bg-overlay-hover"}`}
                >
                  {label}
                </button>
              ))}
            </div>
          </div>
          <div>
            <h3 className="mb-2 text-[11px] font-semibold tracking-wider text-ink-3 uppercase">{t("Appearance")}</h3>
            <AppearancePicker />
          </div>
          <KeyBarSetting />
          <TerminalSetting />
        </div>
      </section>
    </div>
  );
}
