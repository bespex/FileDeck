// The keyboard (D35, docs/gestaltung.md "Tastatur"): every function without a mouse. One handler for
// the window; what a key does depends on the area that has the focus (source bar, a pane, transfers).

import { toggleDevtools } from "./backend";
import * as deck from "./state/deck";
import { type Side, deckStore } from "./state/deck";
import { uiStore } from "./state/ui";
import { askTransfer, newMenu, sourceCaps } from "./components/Pane";
import { asksStore } from "./state/asks";

type Area = "sources" | "pane0" | "pane1" | "transfers";

function areaOf(el: Element | null): Area | null {
  return (el?.closest("[data-area]")?.getAttribute("data-area") as Area) ?? null;
}

/** Ctrl+Tab / Ctrl+Shift+Tab: source bar → left pane → right pane → transfers, in a circle. */
function cycle(back: boolean) {
  const { dual } = deckStore.get();
  const order: Area[] = dual ? ["sources", "pane0", "pane1", "transfers"] : ["sources", "pane0", "transfers"];
  const now = areaOf(document.activeElement) ?? "pane0";
  const next = order[(order.indexOf(now) + (back ? order.length - 1 : 1)) % order.length];
  focusArea(next);
}

export function focusArea(area: Area) {
  if (area === "pane0" || area === "pane1") {
    const side = (area === "pane0" ? 0 : 1) as Side;
    deck.setActive(side);
    document.querySelector<HTMLElement>(`[data-pane="${side}"]`)?.focus();
  } else {
    const el = document.querySelector<HTMLElement>(`[data-area="${area}"]`);
    // The source bar: the source open in the active pane, so the arrow keys start where one is.
    // The transfers: the first job, else a button of the bar
    const first =
      area === "sources"
        ? (el?.querySelector<HTMLElement>(`button[data-source="${deckStore.get().panes[deckStore.get().active].source}"]`) ?? el?.querySelector<HTMLElement>("button[data-source]"))
        : el?.querySelector<HTMLElement>("li[tabindex]");
    (first ?? el?.querySelector<HTMLElement>("button, [tabindex]") ?? el)?.focus();
  }
}

const blocked = () => {
  const u = uiStore.get();
  return !!(u.menu || u.confirmDelete || u.confirmTransfer || u.picker || u.openWith || u.connect || asksStore.get().length);
};

export function onKey(e: KeyboardEvent) {
  if (e.key === "F12") {
    // Says so when there is no inspector (a release build, or the call failed)
    toggleDevtools().catch((err) => uiStore.set((u) => ({ ...u, notice: `Inspector: ${String(err)}` })));
    e.preventDefault();
    return;
  }
  const typing = e.target instanceof Element && e.target.closest("input, textarea, [contenteditable=true]");
  if (typing || blocked()) return;
  const { active, dual } = deckStore.get();
  const area = areaOf(document.activeElement);
  const side: Side = area === "pane1" ? 1 : area === "pane0" ? 0 : active;
  const ctrl = e.ctrlKey || e.metaKey;
  const handled = (() => {
    switch (true) {
      case e.key === "F9":
        deck.setDual(!dual);
        return true;
      case ctrl && e.key.toLowerCase() === "u":
        deck.swap();
        return true;
      case ctrl && e.key === "0":
        focusArea("sources");
        return true;
      case ctrl && e.key === "1":
        focusArea("pane0");
        return true;
      case ctrl && e.key === "2":
        if (dual) focusArea("pane1");
        return true;
      case ctrl && e.key === "3":
        focusArea("transfers");
        return true;
      case ctrl && e.key.toLowerCase() === "z" && !!deck.undoStore.get():
        // Only while the note "… opened · Undo" is there (D40)
        deck.undoOpen();
        return true;
      case ctrl && e.key === "Tab":
        cycle(e.shiftKey);
        return true;
      case e.key === "Tab" && !ctrl:
        if (!dual || area === "sources" || area === "transfers") return false;
        focusArea(side === 0 ? "pane1" : "pane0");
        return true;
    }
    if (area === "transfers" || area === "sources") return false;
    const p = deck.pane(side);
    const list = deck.sorted(p);
    switch (true) {
      case e.key === "ArrowDown":
        deck.moveCursor(side, p.cursor + 1, e.shiftKey);
        return true;
      case e.key === "ArrowUp":
        deck.moveCursor(side, p.cursor - 1, e.shiftKey);
        return true;
      case e.key === "PageDown":
        deck.moveCursor(side, p.cursor + 20, e.shiftKey);
        return true;
      case e.key === "PageUp":
        deck.moveCursor(side, p.cursor - 20, e.shiftKey);
        return true;
      case e.key === "Home":
        deck.moveCursor(side, 0, e.shiftKey);
        return true;
      case e.key === "End":
        deck.moveCursor(side, list.length - 1, e.shiftKey);
        return true;
      case e.key === "Enter" || e.key === "F3":
        if (list[p.cursor]) void deck.activate(side, list[p.cursor], "view", true);
        return true;
      case e.key === "F4":
        if (list[p.cursor]) void deck.activate(side, list[p.cursor], "edit");
        return true;
      case e.key === "Backspace":
        deck.up(side);
        return true;
      case e.key === " " && ctrl:
        deck.select(side, p.cursor, "toggle");
        return true;
      case e.key.toLowerCase() === "a" && ctrl:
        deck.selectAll(side);
        return true;
      case e.key.toLowerCase() === "l" && ctrl:
        window.dispatchEvent(new CustomEvent("filedeck:path", { detail: side }));
        return true;
      case e.key === "F2":
        deck.startRename(side);
        return true;
      case e.key === "F7":
        deck.startMkdir(side);
        return true;
      case ctrl && e.key.toLowerCase() === "n":
        newMenu(side);
        return true;
      case e.key === "F5" || e.key === "F6":
        // F5/F6 into the other pane; with Shift to a place of one's choice (D35)
        if (e.shiftKey) uiStore.set((u) => ({ ...u, picker: { side, move: e.key === "F6" } }));
        else askTransfer(side, e.key === "F6");
        return true;
      case e.key === "Delete": {
        const items = deck.targets(side);
        if (items.length === 0) return true;
        const permanent = e.shiftKey || !(sourceCaps[p.source ?? ""]?.trash ?? true);
        uiStore.set((u) => ({ ...u, confirmDelete: { side, items, permanent } }));
        return true;
      }
      case ctrl && e.shiftKey && e.key.toLowerCase() === "c":
        uiStore.set((u) => ({ ...u, picker: { side, move: false } }));
        return true;
      case ctrl && e.shiftKey && e.key.toLowerCase() === "x":
        uiStore.set((u) => ({ ...u, picker: { side, move: true } }));
        return true;
      case ctrl && e.key.toLowerCase() === "c":
        deck.copyToClipboard(side, false);
        return true;
      case ctrl && e.key.toLowerCase() === "x":
        deck.copyToClipboard(side, true);
        return true;
      case ctrl && e.key.toLowerCase() === "v":
        if (p.source && p.dir) deck.paste({ source: p.source, locator: p.dir });
        return true;
      case e.key === "h" && ctrl:
        deck.toggleHidden();
        return true;
    }
    return false;
  })();
  if (handled) {
    e.preventDefault();
    e.stopPropagation();
  }
}
