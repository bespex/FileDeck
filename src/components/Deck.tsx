import { Columns2, Square } from "lucide-react";
import { t } from "../i18n";
import { deckStore, setActive, setDual, sourceName, type Side } from "../state/deck";
import { useStore } from "../state/store";
import { DRAG_TYPE } from "../state/ui";
import { Pane } from "./Pane";

/**
 * The Deck: one pane or two (F3). Where two do not fit side by side, they become tabs (D15, step 4);
 * resting on the other tab while dragging switches to it.
 */
export function Deck({ tabs }: { tabs: boolean }) {
  const { dual, active, panes } = useStore(deckStore);
  const toggle = (
    <button
      type="button"
      onClick={() => setDual(!dual)}
      title={dual ? t("One pane (F3)") : t("Two panes (F3)")}
      aria-label={dual ? t("One pane (F3)") : t("Two panes (F3)")}
      className="rounded-sx-m p-1 text-ink-3 hover:bg-hover hover:text-ink"
    >
      {dual ? <Square size={15} aria-hidden /> : <Columns2 size={15} aria-hidden />}
    </button>
  );
  if (dual && tabs) {
    return (
      <main aria-label={t("Deck")} className="flex h-full min-w-0 flex-1 flex-col bg-base">
        <div role="tablist" className="flex h-9 shrink-0 items-end gap-1 border-b border-line px-2">
          {([0, 1] as Side[]).map((side) => (
            <button
              key={side}
              role="tab"
              type="button"
              aria-selected={active === side}
              onClick={() => setActive(side)}
              onDragOver={(e) => {
                if (e.dataTransfer.types.includes(DRAG_TYPE) && active !== side) setTimeout(() => setActive(side), 600);
              }}
              className={`max-w-[50%] truncate rounded-t-sx-m px-3 py-1.5 text-sm ${active === side ? "bg-panel text-ink" : "text-ink-3 hover:text-ink"}`}
            >
              {panes[side].source ? `${sourceName(panes[side].source)} · ${panes[side].dir?.split("/").filter(Boolean).pop() ?? "/"}` : t("Empty pane")}
            </button>
          ))}
          <span className="flex-1" />
          {toggle}
        </div>
        <Pane key={active} side={active} narrow />
      </main>
    );
  }
  return (
    <main aria-label={t("Deck")} className="relative flex h-full min-w-0 flex-1 bg-base">
      <Pane side={0} narrow={false} extra={dual ? undefined : toggle} />
      {dual && (
        <>
          <div className="w-px shrink-0 bg-line" />
          <Pane side={1} narrow={false} extra={toggle} />
        </>
      )}
    </main>
  );
}
