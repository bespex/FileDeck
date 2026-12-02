import { useRef } from "react";
import { ArrowLeftRight, Columns2, Eye, EyeOff, Square } from "lucide-react";
import { t } from "../i18n";
import { deckStore, setDual, setSplit, swap, toggleHidden } from "../state/deck";
import { useStore } from "../state/store";
import { LIMITS } from "../layout";

/** How far the bar must be pulled before a second pane comes out. */
const PULL = 40;

const button = "rounded-sx-m p-1.5 text-ink-3 hover:bg-hover hover:text-ink disabled:opacity-40 disabled:hover:bg-transparent";

/**
 * The bar beside the panes (between them when there are two), in the tone of the source bar: what concerns
 * both panes lives here (D25). Its buttons line up with the rows of the panes: one or two panes with
 * the path bar, swapping with the column heads. Dragging its free space moves the split, or pulls a
 * second pane out while there is only one.
 */
export function DeckBar({ deck, draggable }: { deck: React.RefObject<HTMLElement | null>; draggable: boolean }) {
  const { dual, panes } = useStore(deckStore);
  const shown = panes[0].showHidden;
  const start = useRef<{ x: number; left: number; width: number } | null>(null);
  // Each pane keeps its smallest width; on a Deck too small for that, the split stays even
  const limit = (w: number) => Math.min(0.5, LIMITS.pane / w);
  return (
    <div
      role="toolbar"
      aria-orientation="vertical"
      aria-label={t("Both panes")}
      title={draggable ? (dual ? t("Drag to move the split, double-click to even it out") : t("Drag to the left for a second pane")) : undefined}
      className={`sx-chrome fd-deck-bar flex w-9 shrink-0 flex-col items-center pt-[var(--fd-deck-gap)] select-none ${draggable ? "cursor-col-resize" : ""}`}
      onPointerDown={(e) => {
        const box = deck.current?.getBoundingClientRect();
        if (!draggable || !box || e.target !== e.currentTarget) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        start.current = { x: e.clientX, left: box.left, width: box.width };
      }}
      onPointerMove={(e) => {
        const s = start.current;
        if (!s) return;
        const share = (e.clientX - s.left) / s.width;
        if (!dual) {
          if (s.x - e.clientX < PULL) return;
          setDual(true);
        }
        const min = limit(s.width);
        setSplit(Math.min(1 - min, Math.max(min, share)));
      }}
      onPointerUp={() => (start.current = null)}
      onDoubleClick={(e) => e.target === e.currentTarget && dual && setSplit(0.5)}
    >
      {/* The height of the path bar (with the loading line under it) */}
      <div className="flex h-[42px] items-center">
        <button type="button" onClick={() => setDual(!dual)} title={dual ? t("One pane (F3)") : t("Two panes (F3)")} aria-label={dual ? t("One pane (F3)") : t("Two panes (F3)")} className={button}>
          {dual ? <Square size={15} aria-hidden /> : <Columns2 size={15} aria-hidden />}
        </button>
      </div>
      {/* The height of the column heads */}
      <div className="flex h-7 items-center">
        <button type="button" disabled={!dual} onClick={swap} title={t("Swap panes (Ctrl+F3)")} aria-label={t("Swap panes (Ctrl+F3)")} className={button}>
          <ArrowLeftRight size={15} aria-hidden />
        </button>
      </div>
      <div className="my-2 h-px w-5 bg-line" />
      <button
        type="button"
        aria-pressed={shown}
        onClick={toggleHidden}
        title={shown ? t("Hide hidden files (Ctrl+H)") : t("Show hidden files (Ctrl+H)")}
        aria-label={shown ? t("Hide hidden files (Ctrl+H)") : t("Show hidden files (Ctrl+H)")}
        className={`${button} ${shown ? "text-accent-ink" : ""}`}
      >
        {shown ? <EyeOff size={15} aria-hidden /> : <Eye size={15} aria-hidden />}
      </button>
    </div>
  );
}
