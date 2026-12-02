import { useRef } from "react";
import { t } from "../i18n";
import { deckStore, setActive, sourceName, type Side } from "../state/deck";
import { useStore } from "../state/store";
import { DRAG_TYPE } from "../state/ui";
import { DeckBar } from "./DeckBar";
import { Pane } from "./Pane";

/**
 * The Deck: one pane or two (F9), with the Deck bar beside or between them (D25). Where two do not fit
 * side by side, they become tabs (D15, step 4); resting on the other tab while dragging switches to it.
 */
export function Deck({ tabs }: { tabs: boolean }) {
  const { dual, active, panes, split } = useStore(deckStore);
  const box = useRef<HTMLElement>(null);
  if (dual && tabs) {
    return (
      <main ref={box} aria-label={t("Deck")} className="fd-deck relative isolate flex min-h-0 min-w-0 flex-1">
        <div aria-hidden className="sx-chrome fd-deck-ground absolute inset-0 -z-10" />
        <div className="fd-pane flex min-w-0 flex-1 flex-col bg-base">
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
          </div>
          <Pane key={active} side={active} narrow />
        </div>
        <DeckBar deck={box} draggable={false} />
      </main>
    );
  }
  return (
    <main ref={box} aria-label={t("Deck")} className="fd-deck relative isolate flex min-h-0 min-w-0 flex-1">
      {/* The ground: in the source bar's tone, without rebinding the colours of the panes on it */}
      <div aria-hidden className="sx-chrome fd-deck-ground absolute inset-0 -z-10" />
      <div className="fd-pane flex min-w-0" style={{ flex: dual ? `${split} 1 0` : "1 1 0" }}>
        <Pane side={0} narrow={false} />
      </div>
      <DeckBar deck={box} draggable />
      {dual && (
        <div className="fd-pane flex min-w-0" style={{ flex: `${1 - split} 1 0` }}>
          <Pane side={1} narrow={false} />
        </div>
      )}
    </main>
  );
}
