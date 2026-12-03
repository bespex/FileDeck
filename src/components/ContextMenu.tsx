import { useEffect, useRef, useState } from "react";
import { Check, ChevronRight } from "lucide-react";
import { keyLabel } from "../i18n";
import { closeMenu, SEPARATOR, uiStore, type MenuEntry } from "../state/ui";
import { useStore } from "../state/store";

const WIDTH = 260;
const heightOf = (items: MenuEntry[]) => items.reduce((h, i) => h + (i === SEPARATOR ? 9 : 32), 16);

/**
 * One panel of the menu. An item with `items` opens its own panel beside it: by pointing at it, by
 * Enter or →; ← or Esc goes back to this one. The keys stay in the panel that has the focus.
 */
function MenuPanel({ items, x, y, onBack, focus = true }: { items: MenuEntry[]; x: number; y: number; onBack?: () => void; focus?: boolean }) {
  const ref = useRef<HTMLDivElement>(null);
  const [sub, setSub] = useState<{ index: number; x: number; y: number; focus: boolean } | null>(null);
  useEffect(() => {
    // Pointing at a submenu only shows it; the keys stay where they were
    if (focus) ref.current?.querySelector<HTMLButtonElement>(":scope > button:not(:disabled)")?.focus();
  }, [focus]);
  const switches = items.some((i) => i !== SEPARATOR && i.checked !== undefined);
  const icons = items.some((i) => i !== SEPARATOR && i.icon);
  // Keep it inside the window
  const left = Math.max(8, Math.min(x, window.innerWidth - WIDTH));
  const top = Math.max(8, Math.min(y, window.innerHeight - heightOf(items)));
  const openSub = (index: number, el: HTMLElement, focus: boolean) => {
    const r = el.getBoundingClientRect();
    // Right of this panel, or left of it when the window ends
    const sx = r.right + WIDTH > window.innerWidth ? r.left - WIDTH + 4 : r.right - 4;
    setSub({ index, x: sx, y: r.top - 4, focus });
  };
  const subItems = sub && items[sub.index] !== SEPARATOR ? (items[sub.index] as Exclude<MenuEntry, typeof SEPARATOR>).items : undefined;
  return (
    <div
      ref={ref}
      role="menu"
      style={{ left, top }}
      className="fixed z-50 min-w-[220px] rounded-sx-m border border-overlay-line bg-overlay py-1 fd-float"
      onKeyDown={(e) => {
        if (e.target instanceof HTMLElement && e.target.closest("[role=menu]") !== ref.current) return;
        const buttons = [...(ref.current?.querySelectorAll<HTMLButtonElement>(":scope > button:not(:disabled)") ?? [])];
        const i = buttons.indexOf(document.activeElement as HTMLButtonElement);
        if (e.key === "ArrowDown") buttons[(i + 1) % buttons.length]?.focus();
        else if (e.key === "ArrowUp") buttons[(i - 1 + buttons.length) % buttons.length]?.focus();
        else if (e.key === "ArrowRight" && buttons[i]?.dataset.index && buttons[i].getAttribute("aria-haspopup"))
          openSub(Number(buttons[i].dataset.index), buttons[i], true);
        else if ((e.key === "ArrowLeft" || e.key === "Escape") && onBack) onBack();
        else if (e.key === "Escape") closeMenu();
        else return;
        e.preventDefault();
        e.stopPropagation();
      }}
    >
      {items.map((item, i) =>
        item === SEPARATOR ? (
          <div key={i} role="separator" className="my-1 border-t border-overlay-line" />
        ) : (
          <button
            key={i}
            type="button"
            data-index={i}
            role={item.checked === undefined ? "menuitem" : "menuitemcheckbox"}
            aria-checked={item.checked}
            aria-haspopup={item.items ? "menu" : undefined}
            aria-expanded={item.items ? sub?.index === i : undefined}
            disabled={item.disabled}
            title={item.title}
            onMouseEnter={(e) => (item.items ? openSub(i, e.currentTarget, false) : sub && setSub(null))}
            onClick={(e) => {
              if (item.items) return openSub(i, e.currentTarget, true);
              closeMenu();
              item.run?.();
            }}
            className={`flex w-full items-center justify-between gap-6 px-3 py-1.5 text-left text-sm outline-none hover:bg-overlay-hover focus:bg-overlay-hover disabled:opacity-40 ${item.danger ? "text-danger" : "text-ink"} ${sub?.index === i ? "bg-overlay-hover" : ""}`}
          >
            <span className="flex min-w-0 items-center gap-2">
              {/* Switches get a column for the mark, so their labels line up with the others */}
              {switches && <Check size={14} aria-hidden className={item.checked ? "text-accent" : "invisible"} />}
              {item.icon ?? (icons && <span className="w-[13px] shrink-0" aria-hidden />)}
              <span className="truncate">{item.label}</span>
            </span>
            {item.items ? <ChevronRight size={14} className="shrink-0 text-ink-3" aria-hidden /> : item.keys && <span className="text-xs text-ink-3">{keyLabel(item.keys)}</span>}
          </button>
        ),
      )}
      {sub && subItems && (
        <MenuPanel
          // A new panel per item: its focus effect runs again
          key={`${sub.index}:${sub.focus}`}
          items={subItems}
          focus={sub.focus}
          x={sub.x}
          y={sub.y}
          onBack={() => {
            const back = ref.current?.querySelector<HTMLButtonElement>(`:scope > button[data-index="${sub.index}"]`);
            setSub(null);
            back?.focus();
          }}
        />
      )}
    </div>
  );
}

/** A context menu at the pointer; Esc, a click elsewhere or a choice closes it. Arrow keys move. */
export function ContextMenu() {
  const { menu } = useStore(uiStore);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!menu) return;
    const close = (e: MouseEvent) => !ref.current?.contains(e.target as Node) && closeMenu();
    window.addEventListener("mousedown", close);
    return () => window.removeEventListener("mousedown", close);
  }, [menu]);
  if (!menu) return null;
  return (
    <div ref={ref}>
      <MenuPanel key={`${menu.x}:${menu.y}`} items={menu.items} x={menu.x} y={menu.y} />
    </div>
  );
}
