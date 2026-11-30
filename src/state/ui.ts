// What floats over the window: a context menu, a confirmation, the target picker, the label beside the
// pointer while dragging (docs/gestaltung.md, "Drag & Drop").

import type { FileEntry } from "../backend";
import type { Moving, Side } from "./deck";
import { store } from "./store";

export interface MenuItem {
  label: string;
  keys?: string;
  danger?: boolean;
  disabled?: boolean;
  run: () => void;
}

export interface UiState {
  menu: { x: number; y: number; items: MenuItem[] } | null;
  /** Delete: which entries in which pane, for good or into the trash. */
  confirmDelete: { side: Side; items: FileEntry[]; permanent: boolean } | null;
  /** F5 / Shift+F5: say where it goes, Enter starts (D14). */
  confirmTransfer: { side: Side; move: boolean; label: string } | null;
  /** Ctrl+Shift+C / X: choose the target (sources and their recent folders). */
  picker: { side: Side; move: boolean } | null;
  /** The label beside the pointer while dragging. */
  dragLabel: { text: string; x: number; y: number } | null;
}

export const uiStore = store<UiState>({ menu: null, confirmDelete: null, confirmTransfer: null, picker: null, dragLabel: null });

export const closeMenu = () => uiStore.set((s) => (s.menu ? { ...s, menu: null } : s));

/** What is being dragged right now (dataTransfer cannot be read during dragover). */
export let dragging: Moving | null = null;
export const setDragging = (m: Moving | null) => {
  dragging = m;
};

export const DRAG_TYPE = "application/x-quaideck";
