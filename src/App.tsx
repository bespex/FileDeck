import { useEffect, useState } from "react";
import { Connect } from "./components/Connect";
import { KeyBar } from "./components/KeyBar";
import { AppPicker, AskDialog, DeleteDialog, DragLabel, LockedPaneDialog, NoticeDialog, StatsDialog, TargetPicker, TransferConfirm } from "./components/Dialogs";
import { ContextMenu } from "./components/ContextMenu";
import { Deck } from "./components/Deck";
import { Divider } from "./components/Divider";
import { SourceBar } from "./components/SourceBar";
import { Settings } from "./components/Settings";
import { Transfers } from "./components/Transfers";
import { onKey } from "./keys";
import { LIMITS, clamp, useLayout } from "./layout";
import { startAsks } from "./state/asks";
import { deckStore, startDeck } from "./state/deck";
import { startSources } from "./state/sources";
import { startTargets } from "./state/targets";
import { useStore } from "./state/store";
import { changed, startTransfers } from "./state/transfers";
import { onFileDrop } from "./backend";
import { carriesFiles, disarmDrop, DRAG_TYPE, dragging, endDrag, isOutside, runArmedDrop, setDragging, SOURCE_DRAG_TYPE, SYSTEM_SOURCE } from "./state/ui";

function useWidth() {
  const [w, setW] = useState(window.innerWidth);
  useEffect(() => {
    const on = () => setW(window.innerWidth);
    window.addEventListener("resize", on);
    return () => window.removeEventListener("resize", on);
  }, []);
  return w;
}

/**
 * The window: source bar, Deck, transfers (docs/gestaltung.md). When it gets narrow, space goes in a fixed
 * order (D15): the transfer bar becomes slim, then the source bar shows only symbols, columns go in the
 * panes, and two panes become tabs. A folded bar opens as a panel over the Deck.
 */
export default function App() {
  const [layout, change] = useLayout();
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [overlay, setOverlay] = useState<null | "sources" | "transfers">(null);
  const { dual } = useStore(deckStore);
  const width = useWidth();
  const news = useStore(changed);

  useEffect(() => {
    void startSources();
    void startTargets();
    startDeck();
    startTransfers();
    startAsks();
    window.addEventListener("keydown", onKey);
    // Files from another program (M9) count as dragged from the moment they enter, so the drop zones
    // take them like FileDeck's own entries; their paths come with the drop
    const enter = (e: DragEvent) => {
      const types = Array.from(e.dataTransfer?.types ?? []);
      if (!dragging && carriesFiles(e.dataTransfer) && !types.includes(DRAG_TYPE) && !types.includes(SOURCE_DRAG_TYPE))
        setDragging({ source: SYSTEM_SOURCE, locators: [] });
    };
    // Each dragover starts without a promise; the drop zone under the pointer makes one (capture runs first)
    const over = () => disarmDrop();
    // A drop beside every zone: nothing happens, and WebKit must not open the file in the window
    const dropped = (e: DragEvent) => {
      e.preventDefault();
      runArmedDrop();
    };
    window.addEventListener("dragenter", enter, true);
    window.addEventListener("dragover", over, true);
    window.addEventListener("dragend", endDrag);
    window.addEventListener("drop", dropped);
    // Drops that carry file paths come through Tauri, not as the page's drop
    const off = onFileDrop((e) => {
      if (e.type === "drop") runArmedDrop(e.paths);
      else {
        disarmDrop();
        if (isOutside(dragging)) endDrag();
      }
    });
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("dragenter", enter, true);
      window.removeEventListener("dragover", over, true);
      window.removeEventListener("dragend", endDrag);
      window.removeEventListener("drop", dropped);
      void off.then((f) => f());
    };
  }, []);

  const panes = dual ? 2 : 1;
  const fits = (sources: number, transfers: number) => width >= sources + transfers + panes * LIMITS.pane + LIMITS.deckBar + 2;
  const slimTransfers = !fits(layout.sources, layout.transfers);
  const compactSources = slimTransfers && !fits(layout.sources, LIMITS.transfersSlim);
  const sourcesWidth = compactSources ? 48 : layout.sources;
  const transfersOpen = layout.transfersOpen && !slimTransfers;
  const tabs = dual && width - sourcesWidth - (transfersOpen ? layout.transfers : LIMITS.transfersSlim) - LIMITS.deckBar < 2 * LIMITS.pane;

  // News in the transfer bar opens it, if there is room; else its badge tells (D20, D43). Folded by the
  // user, it stays folded until the next news.
  useEffect(() => {
    if (news > 0 && !layout.transfersOpen && !slimTransfers) change({ transfersOpen: true });
  }, [news]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    if (!overlay) return;
    const key = (e: KeyboardEvent) => e.key === "Escape" && setOverlay(null);
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [overlay]);

  return (
    <div className="relative flex h-screen w-screen overflow-hidden bg-base text-ink">
      <div style={{ width: sourcesWidth }} className="h-full shrink-0">
        <SourceBar compact={compactSources} onSettings={() => setSettingsOpen(true)} />
      </div>
      {!compactSources && (
        <Divider side="left" width={layout.sources} onWidth={(w) => change({ sources: clamp(w, LIMITS.sources) })} onReset={() => change({ sources: LIMITS.sources.standard })} />
      )}
      {compactSources && <div className="w-px shrink-0 bg-line" />}
      <div className="flex h-full min-w-0 flex-1 flex-col">
        <Deck tabs={tabs} />
        <KeyBar />
      </div>
      {transfersOpen && (
        <Divider
          side="right"
          width={layout.transfers}
          onWidth={(w) => change({ transfers: clamp(w, LIMITS.transfers) })}
          onReset={() => change({ transfers: LIMITS.transfers.standard })}
        />
      )}
      <div style={{ width: transfersOpen ? layout.transfers : LIMITS.transfersSlim }} className="h-full shrink-0 border-l border-line">
        <Transfers
          open={transfersOpen}
          overlay={false}
          onToggle={() => (slimTransfers ? setOverlay(overlay === "transfers" ? null : "transfers") : change({ transfersOpen: !layout.transfersOpen }))}
        />
      </div>
      {overlay === "transfers" && (
        <div className="absolute inset-y-0 right-10 z-30 border-l border-line" style={{ width: Math.min(layout.transfers, width - 80) }}>
          <Transfers open overlay onToggle={() => setOverlay(null)} />
        </div>
      )}
      {settingsOpen && <Settings onClose={() => setSettingsOpen(false)} />}
      <ContextMenu />
      <DeleteDialog />
      <TransferConfirm />
      <LockedPaneDialog />
      <NoticeDialog />
      <StatsDialog />
      <TargetPicker />
      <AppPicker />
      <Connect />
      <AskDialog />
      <DragLabel />
    </div>
  );
}
