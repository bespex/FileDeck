import { useEffect, useState } from "react";
import { settings } from "../backend";
import { keyLabel, t } from "../i18n";
import { onKey } from "../keys";
import { deckStore } from "../state/deck";
import { useStore } from "../state/store";
import { keybarStore } from "../state/ui";

interface Key {
  /** As typed: "F5", "Shift+F5", "Ctrl+N" */
  keys: string;
  label: string;
  disabled?: boolean;
}

if (typeof window !== "undefined") {
  void settings()
    .then((s) => keybarStore.set(s.keybar !== false))
    .catch(() => {});
}

/** Below this window height the bar would eat the list (D15: the window may be 420 px high). */
const MIN_HEIGHT = 520;

/**
 * The key bar (D35): the main keys in one line, as in Norton and Midnight Commander. Holding Shift or
 * Ctrl shows what they add. Each key is a button that does what the key does; what does not fit in the line is cut off whole.
 */
export function KeyBar() {
  const on = useStore(keybarStore);
  const { dual } = useStore(deckStore);
  const [mods, setMods] = useState({ shift: false, ctrl: false });
  const [tall, setTall] = useState(() => window.innerHeight >= MIN_HEIGHT);
  useEffect(() => {
    // WebKitGTK still reports the modifier as held on the keyup of that very key: the key itself says
    const set = (e: KeyboardEvent) => {
      const up = e.type === "keyup";
      const shift = up && e.key === "Shift" ? false : e.shiftKey;
      const ctrl = up && (e.key === "Control" || e.key === "Meta") ? false : e.ctrlKey || e.metaKey;
      setMods((m) => (m.shift === shift && m.ctrl === ctrl ? m : { shift, ctrl }));
    };
    const reset = () => setMods({ shift: false, ctrl: false });
    const resize = () => setTall(window.innerHeight >= MIN_HEIGHT);
    window.addEventListener("keydown", set, true);
    window.addEventListener("keyup", set, true);
    window.addEventListener("blur", reset);
    window.addEventListener("resize", resize);
    return () => {
      window.removeEventListener("keydown", set, true);
      window.removeEventListener("keyup", set, true);
      window.removeEventListener("blur", reset);
      window.removeEventListener("resize", resize);
    };
  }, []);
  if (!on || !tall) return null;

  const keys: Key[] = mods.ctrl
    ? [
        { keys: "Ctrl+N", label: t("New …") },
        { keys: "Ctrl+U", label: t("Swap"), disabled: !dual },
        { keys: "Ctrl+H", label: t("Hidden") },
        { keys: "Ctrl+L", label: t("Path") },
        { keys: "Ctrl+C", label: t("Copy") },
        { keys: "Ctrl+X", label: t("Cut") },
        { keys: "Ctrl+V", label: t("Paste") },
      ]
    : mods.shift
      ? [
          { keys: "F2", label: t("Rename") },
          { keys: "Shift+F5", label: t("Copy to …") },
          { keys: "Shift+F6", label: t("Move to …") },
          { keys: "F7", label: t("New folder") },
          { keys: "Shift+Del", label: t("Delete for good") },
        ]
      : [
          { keys: "F2", label: t("Rename") },
          { keys: "F3", label: t("View") },
          { keys: "F4", label: t("Edit") },
          { keys: "F5", label: t("Copy"), disabled: !dual },
          { keys: "F6", label: t("Move"), disabled: !dual },
          { keys: "F7", label: t("New folder") },
          { keys: "Del", label: t("Delete") },
          { keys: "F9", label: dual ? t("One pane") : t("Two panes") },
        ];

  // The button sends the key to the same handler as the keyboard does
  const press = (k: Key) => {
    const parts = k.keys.split("+");
    const key = parts[parts.length - 1];
    onKey(
      new KeyboardEvent("keydown", {
        key: key === "Del" ? "Delete" : key.length === 1 ? key.toLowerCase() : key,
        shiftKey: parts.includes("Shift"),
        ctrlKey: parts.includes("Ctrl"),
      }),
    );
  };

  return (
    <div role="toolbar" aria-label={t("Keys")} className="sx-chrome fd-deck-ground flex h-7 shrink-0 flex-wrap content-start items-center gap-x-1 overflow-hidden border-t border-line px-2 text-xs select-none">
      {keys.map((k) => (
        <button
          key={k.keys}
          type="button"
          disabled={k.disabled}
          // Keep the focus where it is: the key acts on the pane that has it
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => press(k)}
          className="flex h-7 shrink-0 items-center rounded-sx-s px-1.5 whitespace-nowrap text-ink-2 hover:bg-hover hover:text-ink disabled:opacity-40 disabled:hover:bg-transparent"
        >
          {/* On one baseline: the key is monospace and smaller, so centring the boxes would lift it */}
          <span className="flex items-baseline gap-1.5">
            <kbd className="font-mono text-[11px] text-ink-3">{keyLabel(k.keys)}</kbd>
            <span>{k.label}</span>
          </span>
        </button>
      ))}
    </div>
  );
}
