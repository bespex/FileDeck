import { useEffect, useRef } from "react";
import { Check } from "lucide-react";
import { keyLabel } from "../i18n";
import { closeMenu, SEPARATOR, uiStore } from "../state/ui";
import { useStore } from "../state/store";

/** A context menu at the pointer; Esc, a click elsewhere or a choice closes it. Arrow keys move. */
export function ContextMenu() {
  const { menu } = useStore(uiStore);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!menu) return;
    ref.current?.querySelector<HTMLButtonElement>("button:not(:disabled)")?.focus();
    const close = (e: MouseEvent) => !ref.current?.contains(e.target as Node) && closeMenu();
    window.addEventListener("mousedown", close);
    return () => window.removeEventListener("mousedown", close);
  }, [menu]);
  if (!menu) return null;
  // Keep it inside the window
  const x = Math.min(menu.x, window.innerWidth - 260);
  const switches = menu.items.some((i) => i !== SEPARATOR && i.checked !== undefined);
  const height = menu.items.reduce((h, i) => h + (i === SEPARATOR ? 9 : 32), 16);
  const y = Math.max(8, Math.min(menu.y, window.innerHeight - height));
  return (
    <div
      ref={ref}
      role="menu"
      style={{ left: x, top: y }}
      className="fixed z-50 min-w-[220px] rounded-sx-m border border-overlay-line bg-overlay py-1 fd-float"
      onKeyDown={(e) => {
        const buttons = [...(ref.current?.querySelectorAll<HTMLButtonElement>("button:not(:disabled)") ?? [])];
        const i = buttons.indexOf(document.activeElement as HTMLButtonElement);
        if (e.key === "ArrowDown") buttons[(i + 1) % buttons.length]?.focus();
        else if (e.key === "ArrowUp") buttons[(i - 1 + buttons.length) % buttons.length]?.focus();
        else if (e.key === "Escape") closeMenu();
        else return;
        e.preventDefault();
        e.stopPropagation();
      }}
    >
      {menu.items.map((item, i) =>
        item === SEPARATOR ? (
          <div key={i} role="separator" className="my-1 border-t border-overlay-line" />
        ) : (
          <button
            key={i}
            type="button"
            role={item.checked === undefined ? "menuitem" : "menuitemcheckbox"}
            aria-checked={item.checked}
            disabled={item.disabled}
            onClick={() => {
              closeMenu();
              item.run();
            }}
            className={`flex w-full items-center justify-between gap-6 px-3 py-1.5 text-left text-sm outline-none hover:bg-overlay-hover focus:bg-overlay-hover disabled:opacity-40 ${item.danger ? "text-danger" : "text-ink"}`}
          >
            <span className="flex items-center gap-2">
              {/* Switches get a column for the mark, so their labels line up with the others */}
              {switches && <Check size={14} aria-hidden className={item.checked ? "text-accent" : "invisible"} />}
              {item.label}
            </span>
            {item.keys && <span className="text-xs text-ink-3">{keyLabel(item.keys)}</span>}
          </button>
        ),
      )}
    </div>
  );
}
