// What floats over the window: a context menu, a confirmation, the target picker, the label beside the
// pointer while dragging (docs/gestaltung.md, "Drag & Drop").

import type { ReactNode } from "react";
import { inTauri, type FileEntry, type Role } from "../backend";
import type { Moving, Side } from "./deck";
import { store } from "./store";

export interface MenuItem {
  label: string;
  keys?: string;
  danger?: boolean;
  disabled?: boolean;
  /** A switch: the label stays, a check mark says it is on. */
  checked?: boolean;
  /** A small symbol before the label (a target's flag). */
  icon?: ReactNode;
  title?: string;
  /** A submenu instead of an action. */
  items?: MenuEntry[];
  run?: () => void;
}

/** A line between groups of a menu. */
export const SEPARATOR = "-" as const;
export type MenuEntry = MenuItem | typeof SEPARATOR;

export interface UiState {
  menu: { x: number; y: number; items: MenuEntry[] } | null;
  /** Delete: which entries in which pane, for good or into the trash. */
  confirmDelete: { side: Side; items: FileEntry[]; permanent: boolean } | null;
  /** F5 / F6: say where it goes, Enter starts (D35). */
  confirmTransfer: { side: Side; move: boolean; label: string } | null;
  /** Ctrl+Shift+C / X: choose the target (sources and their recent folders). */
  picker: { side: Side; move: boolean } | null;
  /** "View with … / Edit with …": choose the program for this kind of file (D35). */
  openWith: { side: Side; entry: FileEntry; role: Role } | null;
  /** The assistant "Connect source" (M7): a new server (perhaps with pasted text), or check and repair a source. */
  connect: { text?: string } | { repair: string } | null;
  /** The source whose name is being edited in the source bar. */
  renameSource: string | null;
  /** A locked pane was asked to open another source: where else, or unlock (D27). */
  lockedPane: { side: Side; source: string; at?: string } | null;
  /** Folder statistics are shown for this folder. */
  stats: { source: string; dir: string } | null;
  /** A short message after something failed that has no place of its own (a terminal did not start). */
  notice: string | null;
  /** The label beside the pointer while dragging: where it goes, and whether Shift makes it a move. */
  dragLabel: { target: string; move: boolean; x: number; y: number } | null;
}

export const uiStore = store<UiState>({ menu: null, confirmDelete: null, confirmTransfer: null, picker: null, openWith: null, connect: null, renameSource: null, lockedPane: null, stats: null, notice: null, dragLabel: null });

export const closeMenu = () => uiStore.set((s) => (s.menu ? { ...s, menu: null } : s));

/** Puts text on the clipboard. WebKitGTK may refuse the async API; the old way still works there. */
export async function copyText(text: string) {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    const area = document.createElement("textarea");
    area.value = text;
    area.style.position = "fixed";
    area.style.opacity = "0";
    document.body.append(area);
    area.select();
    document.execCommand("copy");
    area.remove();
  }
}

/** What is being dragged right now (dataTransfer cannot be read during dragover). */
export let dragging: Moving | null = null;
export const setDragging = (m: Moving | null) => {
  dragging = m;
};

/**
 * Files dragged in from another program (M9): their paths come only with the drop (Tauri), so while
 * they are on the way they stand as this empty `Moving` from the source that reaches any local path.
 */
export const SYSTEM_SOURCE = "local:system";
export const isOutside = (m: Moving | null) => !!m && m.source === SYSTEM_SOURCE && m.locators.length === 0;

/** Whether a drag carries files: FileDeck's own entries or files from another program. */
export function carriesFiles(dt: DataTransfer | null): boolean {
  if (!dt) return false;
  const types = Array.from(dt.types);
  return types.includes(DRAG_TYPE) || types.includes("Files") || types.includes("text/uri-list");
}

/**
 * The drop the last dragover promised (target and move), to run when the drop comes. A drop arrives
 * one of two ways: as the page's `drop` event, or, when it carries file paths (local entries, files
 * from another program), only through Tauri (`be.onFileDrop`), which keeps it from the page. Both run
 * this, so the label and the drop always agree. Every dragover first clears it (capture on the
 * window), and the drop zone under the pointer arms it again.
 */
type DropRun = (what: Moving, move: boolean) => void;
let armed: { run: DropRun; move: boolean; what: Moving | null } | null = null;
export function armDrop(run: DropRun, move: boolean) {
  // Kept with the drop: the dragend of an own drag may come before Tauri reports the drop
  armed = { run, move, what: dragging };
}
export const disarmDrop = () => {
  armed = null;
};

/** Runs the armed drop: with the paths Tauri reports for files from outside, else with what was dragged. */
export function runArmedDrop(paths: string[] = []) {
  const a = armed;
  armed = null;
  const what = a && (isOutside(a.what) || !a.what) ? (paths.length ? { source: SYSTEM_SOURCE, locators: paths } : null) : a?.what;
  endDrag();
  if (a && what && what.locators.length) a.run(what, a.move);
}

/** However a drag ends: nothing dragged any more, no label. */
export function endDrag() {
  dragging = null;
  uiStore.set((u) => (u.dragLabel ? { ...u, dragLabel: null } : u));
}

/** `file://` URIs of local paths, for other programs (`text/uri-list`, lines end with CRLF). */
export const fileUris = (paths: string[]) => paths.map((p) => `file://${p.split("/").map(encodeURIComponent).join("/")}`).join("\r\n");

/** Shows where a drop goes. Answers that arrive late (the source bar looks the folder up) are dropped:
 *  `seq` is the number `dragSeq()` gave when the lookup began. */
let lastSeq = 0;
export const dragSeq = () => ++lastSeq;
export function showDragLabel(target: string, move: boolean, x: number, y: number, seq = dragSeq()) {
  if (seq < lastSeq || !dragging) return;
  uiStore.set((u) => ({ ...u, dragLabel: { target, move, x, y } }));
}

export const DRAG_TYPE = "application/x-filedeck";

/**
 * Whether a drop moves (Shift) or copies, the same for the label and the drop itself.
 *
 * In the app (WebKitGTK) `shiftKey` of a drag event is the state of the last key event the page saw:
 * while GTK drags, the keyboard goes to the drag, so Shift pressed during the drag is missed and one
 * released during it stays "pressed" for the next drag. GTK itself does see it, and narrows the
 * actions on offer to "move" while Shift is held: that arrives as `effectAllowed`. The preview
 * (Chromium) keeps the page's own `effectAllowed` and reports `shiftKey` correctly.
 */
export function dragMoves(e: { shiftKey: boolean; dataTransfer: DataTransfer | null }): boolean {
  if (!inTauri) return e.shiftKey;
  return e.dataTransfer?.effectAllowed === "move";
}
/** A source dragged from the source bar onto a pane opens there (D40). */
export const SOURCE_DRAG_TYPE = "application/x-filedeck-source";
/** The source being dragged, so the panes can show where it would open. */
export const sourceDragStore = store<string | null>(null);

/** The key bar under the Deck (D35); a setting, on by default. */
export const keybarStore = store<boolean>(true);
