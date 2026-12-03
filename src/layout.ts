// Widths of the three zones: dragged by the user, kept per machine (docs/gestaltung.md, rule 4 and
// "Fenstergrößen"). A double click on a divider brings the default back.

import { useCallback, useEffect, useState } from "react";
import { setUiState, uiState } from "./backend";

export interface Layout {
  sources: number;
  transfers: number;
  transfersOpen: boolean;
}

export const LIMITS = {
  sources: { min: 180, standard: 240, max: 420 },
  transfers: { min: 260, standard: 320, max: 520 },
  /** The folded transfer bar: symbol and badge */
  transfersSlim: 40,
  pane: 320,
  /** The bar beside or between the panes (D25) */
  deckBar: 36,
} as const;

const DEFAULT: Layout = { sources: LIMITS.sources.standard, transfers: LIMITS.transfers.standard, transfersOpen: false };

export const clamp = (v: number, { min, max }: { min: number; max: number }) => Math.round(Math.min(max, Math.max(min, v)));

export function useLayout(): [Layout, (change: Partial<Layout>) => void] {
  const [layout, setLayout] = useState<Layout>(DEFAULT);
  useEffect(() => {
    void uiState()
      .then((s) => {
        const saved = s.layout as Partial<Layout> | undefined;
        // The transfer bar starts folded every time and opens on news (D43); widths are kept
        if (saved) setLayout({ ...DEFAULT, ...saved, transfersOpen: false });
      })
      .catch(() => {});
  }, []);
  const change = useCallback((part: Partial<Layout>) => {
    setLayout((old) => {
      const next = { ...old, ...part };
      void setUiState("layout", next);
      return next;
    });
  }, []);
  return [layout, change];
}
