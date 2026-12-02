import { useEffect, useState } from "react";
import { AskDialog, DeleteDialog, DragLabel, LockedPaneDialog, NoticeDialog, StatsDialog, TargetPicker, TransferConfirm } from "./components/Dialogs";
import { ContextMenu } from "./components/ContextMenu";
import { Deck } from "./components/Deck";
import { Divider } from "./components/Divider";
import { Quai } from "./components/Quai";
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
 * The window: Quai, Deck, transfers (docs/gestaltung.md). When it gets narrow, space goes in a fixed
 * order (D15): the transfer bar becomes slim, then the Quai shows only symbols, columns go in the
 * panes, and two panes become tabs. A folded bar opens as a panel over the Deck.
 */
export default function App() {
  const [layout, change] = useLayout();
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [overlay, setOverlay] = useState<null | "quai" | "transfers">(null);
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
  const fits = (quai: number, transfers: number) => width >= quai + transfers + panes * LIMITS.pane + LIMITS.deckBar + 2;
  const slimTransfers = !fits(layout.quai, layout.transfers);
  const compactQuai = slimTransfers && !fits(layout.quai, LIMITS.transfersSlim);
  const quaiWidth = compactQuai ? 48 : layout.quai;
  const transfersOpen = layout.transfersOpen && !slimTransfers;
  const tabs = dual && width - quaiWidth - (transfersOpen ? layout.transfers : LIMITS.transfersSlim) - LIMITS.deckBar < 2 * LIMITS.pane;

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
      <div style={{ width: quaiWidth }} className="h-full shrink-0">
        <Quai compact={compactQuai} onSettings={() => setSettingsOpen(true)} />
      </div>
      {!compactQuai && (
        <Divider side="left" width={layout.quai} onWidth={(w) => change({ quai: clamp(w, LIMITS.quai) })} onReset={() => change({ quai: LIMITS.quai.standard })} />
      )}
      {compactQuai && <div className="w-px shrink-0 bg-line" />}
      <Deck tabs={tabs} />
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
      <AskDialog />
      <DragLabel />
    </div>
  );
}
