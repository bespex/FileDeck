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
import { useStore } from "./state/store";
import { startTransfers, submitted } from "./state/transfers";
import { setDragging, uiStore } from "./state/ui";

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
  const jobsStarted = useStore(submitted);

  useEffect(() => {
    void startSources();
    startDeck();
    startTransfers();
    startAsks();
    window.addEventListener("keydown", onKey);
    // However a drag ends (dropped, cancelled, outside the window): the label beside the pointer goes
    const endDrag = () => {
      setDragging(null);
      uiStore.set((u) => (u.dragLabel ? { ...u, dragLabel: null } : u));
    };
    window.addEventListener("dragend", endDrag);
    window.addEventListener("drop", endDrag);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("dragend", endDrag);
      window.removeEventListener("drop", endDrag);
    };
  }, []);

  const panes = dual ? 2 : 1;
  const fits = (sources: number, transfers: number) => width >= sources + transfers + panes * LIMITS.pane + LIMITS.deckBar + 2;
  const slimTransfers = !fits(layout.sources, layout.transfers);
  const compactSources = slimTransfers && !fits(layout.sources, LIMITS.transfersSlim);
  const sourcesWidth = compactSources ? 48 : layout.sources;
  const transfersOpen = layout.transfersOpen && !slimTransfers;
  const tabs = dual && width - sourcesWidth - (transfersOpen ? layout.transfers : LIMITS.transfersSlim) - LIMITS.deckBar < 2 * LIMITS.pane;

  // A new job opens the bar, if there is room; else its badge tells (briefing B)
  useEffect(() => {
    if (jobsStarted > 0 && !layout.transfersOpen && !slimTransfers) change({ transfersOpen: true });
  }, [jobsStarted]); // eslint-disable-line react-hooks/exhaustive-deps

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
