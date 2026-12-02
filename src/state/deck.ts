// The Deck: one or two panes, each showing a folder of a source (docs/gestaltung.md). Loading keeps
// the old list dimmed until the first batch of the new one is there; after two seconds a sentence says
// what happens, with "Cancel" (rule 6). Folders reload when the core reports a change in them.

import * as be from "../backend";
import type { CoreError, FileEntry } from "../backend";
import { LOCALE } from "../i18n";
import { noteRecent, sourceById } from "./sources";
import { startJob } from "./transfers";
import { store } from "./store";
import { uiStore } from "./ui";

export type SortKey = "name" | "size" | "modified";

export interface Pane {
  source: string | null;
  dir: string | null;
  entries: FileEntry[];
  loading: boolean;
  /** Loading takes longer than two seconds: say so. */
  slow: boolean;
  /** Entries that arrived so far and when loading began (ms), for the note of a slow folder. */
  loaded: number;
  since: number;
  error: CoreError | null;
  /** Locators of the selected entries. */
  selected: string[];
  /** Index (in the sorted list) of the entry with the keyboard cursor. */
  cursor: number;
  anchor: number | null;
  sort: { key: SortKey; desc: boolean };
  editing: { kind: "rename"; locator: string } | { kind: "mkdir" } | { kind: "mkfile" } | null;
  showHidden: boolean;
  /** Locked to its source: opening another one asks first (folders within it stay free). */
  locked: boolean;
}

export interface DeckState {
  panes: [Pane, Pane];
  active: 0 | 1;
  dual: boolean;
  /** The left pane's share of the Deck's width when there are two (dragged at the Deck bar). */
  split: number;
}

const emptyPane = (): Pane => ({
  source: null,
  dir: null,
  entries: [],
  loading: false,
  slow: false,
  loaded: 0,
  since: 0,
  error: null,
  selected: [],
  cursor: 0,
  anchor: null,
  sort: { key: "name", desc: false },
  editing: null,
  showHidden: false,
  locked: false,
});

export const deckStore = store<DeckState>({ panes: [emptyPane(), emptyPane()], active: 0, dual: false, split: 0.5 });

export type Side = 0 | 1;
export const other = (side: Side): Side => (side === 0 ? 1 : 0);

function patch(side: Side, change: Partial<Pane> | ((p: Pane) => Partial<Pane>)) {
  deckStore.set((s) => {
    const panes: [Pane, Pane] = [...s.panes];
    const part = typeof change === "function" ? change(panes[side]) : change;
    panes[side] = { ...panes[side], ...part };
    return { ...s, panes };
  });
}

export const pane = (side: Side) => deckStore.get().panes[side];

// ---- Sorting ----

const collator = () => new Intl.Collator(LOCALE, { numeric: true, sensitivity: "base" });

/** Folders first, then by the chosen key; hidden entries only on request. */
export function sorted(p: Pane): FileEntry[] {
  const c = collator();
  const list = p.showHidden ? [...p.entries] : p.entries.filter((e) => !e.flags.hidden);
  const dir = (e: FileEntry) => (be.isDirLike(e) ? 0 : 1);
  const by: Record<SortKey, (a: FileEntry, b: FileEntry) => number> = {
    name: (a, b) => c.compare(a.name, b.name),
    size: (a, b) => (a.size ?? -1) - (b.size ?? -1) || c.compare(a.name, b.name),
    modified: (a, b) => (a.modified ?? "").localeCompare(b.modified ?? "") || c.compare(a.name, b.name),
  };
  const sign = p.sort.desc ? -1 : 1;
  // Entries without a value for the key (folders have no size) have nothing to reverse: they stay
  // in name order, so turning the direction does not shuffle the folders.
  const unset = (e: FileEntry) => (p.sort.key === "size" ? e.size == null : p.sort.key === "modified" ? !e.modified : false);
  return list.sort(
    (a, b) => dir(a) - dir(b) || (unset(a) && unset(b) ? c.compare(a.name, b.name) : sign * by[p.sort.key](a, b)),
  );
}

export function sortBy(side: Side, key: SortKey) {
  patch(side, (p) => ({ sort: { key, desc: p.sort.key === key ? !p.sort.desc : false } }));
}

/** Hidden files show in both panes or in neither (one switch on the Deck bar). */
export function toggleHidden() {
  deckStore.set((s) => {
    const showHidden = !s.panes[0].showHidden;
    return { ...s, panes: [{ ...s.panes[0], showHidden }, { ...s.panes[1], showHidden }] };
  });
}

// ---- Loading ----

const tokens: [number, number] = [0, 0];

/** Shows `dir` of `source` in the pane. Keeps the selection when the folder stays the same. */
export async function load(side: Side, source: string, dir: string, keepSelection = false) {
  const token = ++tokens[side];
  const same = pane(side).source === source && pane(side).dir === dir;
  patch(side, { source, dir, loading: true, slow: false, loaded: 0, since: Date.now(), error: null, editing: null, ...(same ? {} : { selected: [], cursor: 0, anchor: null }) });
  const slow = setTimeout(() => token === tokens[side] && patch(side, { slow: true }), 2000);
  let first = true;
  let shown = 0;
  const collected: FileEntry[] = [];
  try {
    await be.listDir(source, dir, (batch) => {
      if (token !== tokens[side]) return;
      collected.push(...batch);
      // The first batch replaces the old list at once; the rest follows at most every 150 ms, as
      // every update sorts the whole list again (50,000 entries: docs/NOTIZEN.md)
      const now = performance.now();
      if (!first && now - shown < 150) return;
      shown = now;
      patch(side, { entries: first ? [...batch] : [...collected], loaded: collected.length });
      first = false;
    });
    if (token !== tokens[side]) return;
    const present = new Set(collected.map((e) => e.locator));
    patch(side, (p) => ({
      entries: [...collected],
      loading: false,
      slow: false,
      selected: keepSelection || same ? p.selected.filter((l) => present.has(l)) : [],
    }));
    noteRecent(source, dir);
  } catch (e) {
    if (token !== tokens[side]) return;
    patch(side, { loading: false, slow: false, error: e as CoreError, ...(same ? {} : { entries: [] }) });
  } finally {
    clearTimeout(slow);
  }
}

/** Stops waiting for a slow folder; the old list stays. */
export function cancelLoad(side: Side) {
  tokens[side]++;
  patch(side, { loading: false, slow: false });
}

export const reload = (side: Side) => {
  const p = pane(side);
  if (p.source && p.dir) void load(side, p.source, p.dir, true);
};

/** Opens a source in a pane, in its start folder; the second pane appears if needed. */
/**
 * The last opening of a source that took a pane's place (D40): what the pane showed before, so a slip
 * of the hand costs one click. Only the latest is kept; the note in the pane offers it for a while.
 */
export interface OpenUndo {
  side: Side;
  /** What the pane showed; null when it was empty (then undo empties it, or hides a new second pane). */
  prev: { source: string; dir: string; locked: boolean } | null;
  /** The second pane was hidden and appeared for this. */
  wasSingle: boolean;
  name: string;
  /** Tells notes apart: the same source opened twice is a new note. */
  seq: number;
}
export const undoStore = store<OpenUndo | null>(null);
let undoSeq = 0;

export async function openSource(side: Side, source: string, unlocked = false) {
  const p = pane(side);
  if (p.locked && p.source && p.source !== source && !unlocked) {
    uiStore.set((u) => ({ ...u, lockedPane: { side, source } }));
    return;
  }
  const wasSingle = side === 1 && !deckStore.get().dual;
  const prev = p.source && p.dir && p.source !== source ? { source: p.source, dir: p.dir, locked: p.locked } : null;
  // Opening into an empty, visible pane loses nothing: no note for it
  undoStore.set(prev || wasSingle ? { side, prev, wasSingle, name: sourceById(source)?.name ?? source, seq: ++undoSeq } : null);
  if (side === 1) deckStore.set((s) => ({ ...s, dual: true }));
  setActive(side);
  patch(side, { source, dir: null, entries: [], error: null, loading: true, selected: [] });
  try {
    const root = await be.sourceRoot(source);
    await load(side, source, root);
  } catch (e) {
    patch(side, { loading: false, error: e as CoreError });
  }
}

/** Gives the pane back what it showed before the last opening of a source (D40). */
export function undoOpen() {
  const u = undoStore.get();
  if (!u) return;
  undoStore.set(null);
  if (u.prev) {
    patch(u.side, { source: u.prev.source, locked: u.prev.locked, dir: null, entries: [], error: null, loading: true, selected: [] });
    void load(u.side, u.prev.source, u.prev.dir);
  } else patch(u.side, { source: null, dir: null, entries: [], error: null, loading: false, selected: [] });
  if (u.wasSingle) setDual(false);
  else setActive(u.side);
}

export function navigate(side: Side, dir: string) {
  const p = pane(side);
  if (p.source) void load(side, p.source, dir);
}

export const parentDir = (dir: string) => (dir === "/" ? null : dir.slice(0, dir.replace(/\/+$/, "").lastIndexOf("/")) || "/");

export function up(side: Side) {
  const p = pane(side);
  const parent = p.dir ? parentDir(p.dir) : null;
  if (parent) {
    const from = p.dir!;
    void load(side, p.source!, parent).then(() => {
      const i = sorted(pane(side)).findIndex((e) => e.locator === from);
      if (i >= 0) patch(side, { cursor: i, selected: [from], anchor: i });
    });
  }
}

/** A remote file FileDeck is fetching to work with it, and how far that is. */
export interface Fetching {
  side: Side;
  name: string;
  /** "launching": the copy is there, the application is starting (it needs a moment to show up). */
  phase: "downloading" | "launching";
  done: number;
  total: number | null;
  /** When it began (ms): the note under the path bar waits a moment before it appears. */
  since: number;
}

/** Files FileDeck is fetching to work with them ("source|locator"): their row shows it. */
export const busyStore = store<Record<string, Fetching>>({});
export const busyKey = (source: string, locator: string) => `${source}|${locator}`;
const stoppers = new Map<string, () => void>();

/** Stops the copy of a file for "open with"; nothing is opened then. */
export const cancelOpen = (key: string) => stoppers.get(key)?.();

/** Enter / double click / F3 (view) and F4 / middle click (edit, D35): a folder opens in the pane
 *  (view only), a file in the program for the role. A remote file is downloaded first; its row shows that after a quarter second (local files open at once, no flicker),
 *  and the pane says how far it is and lets the user stop it. */
export async function activate(side: Side, e: FileEntry, role: be.Role = "view") {
  if (be.isDirLike(e)) return role === "view" ? navigate(side, e.locator) : undefined;
  const p = pane(side);
  if (!p.source) return;
  const key = busyKey(p.source, e.locator);
  if (busyStore.get()[key]) return;
  let state: Fetching = { side, name: e.name, phase: "downloading", done: 0, total: e.size, since: Date.now() };
  let visible = false;
  const publish = () => busyStore.set((b) => ({ ...b, [key]: { ...state } }));
  const show = setTimeout(() => {
    visible = true;
    publish();
  }, 250);
  const { done, cancel } = be.openEntry(p.source, e.locator, role, (pr) => {
    state = { ...state, done: pr.done, total: pr.total ?? state.total };
    if (visible) publish();
  });
  stoppers.set(key, cancel);
  try {
    const copied = await done;
    if (copied && visible) {
      // The application takes a moment to appear: keep saying that something is happening
      state = { ...state, phase: "launching" };
      publish();
      await new Promise((r) => setTimeout(r, 1500));
    }
  } catch (err) {
    if ((err as CoreError).kind !== "cancelled") patch(side, { error: err as CoreError });
  } finally {
    clearTimeout(show);
    stoppers.delete(key);
    busyStore.set((b) => {
      const { [key]: _, ...rest } = b;
      return rest;
    });
  }
}

// ---- Panes and focus ----

export function setActive(side: Side) {
  deckStore.set((s) => (s.active === side ? s : { ...s, active: side }));
}

export function setDual(dual: boolean) {
  deckStore.set((s) => ({ ...s, dual, active: dual ? s.active : 0 }));
}

export function setSplit(split: number) {
  deckStore.set((s) => ({ ...s, split }));
}

export function toggleLock(side: Side) {
  patch(side, (p) => ({ locked: !p.locked }));
}

/** Left and right change places (Ctrl+U); the focus goes with its pane. */
export function swap() {
  // A folder still loading would land in the wrong pane: stop both and load them again afterwards
  const loading = [pane(0).loading, pane(1).loading];
  tokens[0]++;
  tokens[1]++;
  deckStore.set((s) => ({ ...s, panes: [s.panes[1], s.panes[0]], active: other(s.active) }));
  if (loading[1]) reload(0);
  if (loading[0]) reload(1);
}

// ---- Selection ----

export function select(side: Side, index: number, how: "only" | "toggle" | "range") {
  const list = sorted(pane(side));
  const e = list[index];
  if (!e) return;
  setActive(side);
  patch(side, (p) => {
    if (how === "toggle") {
      const selected = p.selected.includes(e.locator) ? p.selected.filter((l) => l !== e.locator) : [...p.selected, e.locator];
      return { selected, cursor: index, anchor: index };
    }
    if (how === "range" && p.anchor !== null) {
      const [a, b] = [Math.min(p.anchor, index), Math.max(p.anchor, index)];
      return { selected: list.slice(a, b + 1).map((x) => x.locator), cursor: index };
    }
    return { selected: [e.locator], cursor: index, anchor: index };
  });
}

export function selectAll(side: Side) {
  patch(side, (p) => ({ selected: sorted(p).map((e) => e.locator) }));
}

/** Moves the cursor; with `extend` the selection grows from the anchor (Shift+arrows). */
export function moveCursor(side: Side, to: number, extend: boolean) {
  const list = sorted(pane(side));
  if (list.length === 0) return;
  const index = Math.max(0, Math.min(list.length - 1, to));
  if (extend) {
    patch(side, (p) => {
      const anchor = p.anchor ?? p.cursor;
      const [a, b] = [Math.min(anchor, index), Math.max(anchor, index)];
      return { cursor: index, anchor, selected: list.slice(a, b + 1).map((x) => x.locator) };
    });
  } else patch(side, { cursor: index, anchor: index, selected: [list[index].locator] });
}

/** The entries an action applies to: the selection, else the one under the cursor. */
export function targets(side: Side): FileEntry[] {
  const p = pane(side);
  const list = sorted(p);
  const chosen = list.filter((e) => p.selected.includes(e.locator));
  return chosen.length ? chosen : list[p.cursor] ? [list[p.cursor]] : [];
}

// ---- Actions ----

export function startRename(side: Side) {
  const [e] = targets(side);
  if (e && !e.flags.nameUnreadable) patch(side, { editing: { kind: "rename", locator: e.locator } });
}

export function startMkdir(side: Side) {
  if (pane(side).dir) patch(side, { editing: { kind: "mkdir" } });
}

export function startMkfile(side: Side) {
  if (pane(side).dir) patch(side, { editing: { kind: "mkfile" } });
}

/** A new folder or file is being named: its row stands first in the list. */
export const isNewRow = (p: Pane) => p.editing?.kind === "mkdir" || p.editing?.kind === "mkfile";

export const stopEditing = (side: Side) => patch(side, { editing: null });

/** Ends an inline edit; an error stays in the pane (with its hint) and the field stays open. */
export async function commitEdit(side: Side, name: string): Promise<CoreError | null> {
  const p = pane(side);
  const value = name.trim();
  if (!p.editing || !p.source || !p.dir || !value) {
    stopEditing(side);
    return null;
  }
  try {
    if (p.editing.kind === "mkdir" || p.editing.kind === "mkfile") {
      const made = await (p.editing.kind === "mkdir" ? be.makeFolder : be.makeFile)(p.source, p.dir, value);
      patch(side, { editing: null, selected: [made.locator] });
    } else {
      const at = p.editing.locator;
      if (at.slice(at.lastIndexOf("/") + 1) !== value) await be.renameEntry(p.source, at, value);
      const parent = parentDir(at) ?? "/";
      patch(side, { editing: null, selected: [`${parent === "/" ? "" : parent}/${value}`] });
    }
    return null;
  } catch (e) {
    return e as CoreError;
  }
}

/** Deletes the entries: into the trash where the source has one (D8), else for good. */
export async function remove(side: Side, items: FileEntry[], permanent: boolean): Promise<CoreError | null> {
  const p = pane(side);
  if (!p.source) return null;
  try {
    await be.deleteEntries(
      p.source,
      items.map((e) => e.locator),
      permanent ? "permanent" : "trash",
    );
    patch(side, { selected: [] });
    return null;
  } catch (e) {
    return e as CoreError;
  }
}

// ---- Transfers from the Deck ----

export interface Moving {
  source: string;
  locators: string[];
}

/** Copy or move the pane's targets into the other pane's folder (F5, F6). */
export function toOtherPane(side: Side, move: boolean) {
  const from = pane(side);
  const to = pane(other(side));
  if (!from.source || !to.source || !to.dir) return;
  const items = targets(side).map((e) => ({ source: from.source!, locator: e.locator }));
  void startJob(move ? "move" : "copy", items, { source: to.source, locator: to.dir });
}

export function transferTo(what: Moving, target: be.Endpoint, move: boolean) {
  void startJob(
    move ? "move" : "copy",
    what.locators.map((locator) => ({ source: what.source, locator })),
    target,
  );
}

/** Ctrl+C / Ctrl+X: what to paste with Ctrl+V. */
export const clipboard = store<(Moving & { move: boolean }) | null>(null);

export function copyToClipboard(side: Side, move: boolean) {
  const p = pane(side);
  if (!p.source) return;
  clipboard.set({ source: p.source, locators: targets(side).map((e) => e.locator), move });
}

export function paste(target: be.Endpoint) {
  const c = clipboard.get();
  if (!c) return;
  transferTo(c, target, c.move);
  if (c.move) clipboard.set(null);
}

/** Reloads every pane that shows `dir` of `source`. */
export function folderChanged(source: string, dir: string) {
  for (const side of [0, 1] as Side[]) {
    const p = pane(side);
    if (p.source === source && p.dir === dir && !p.loading) void load(side, source, dir, true);
  }
}

let started = false;
export function startDeck() {
  if (started) return;
  started = true;
  void be.onDirChanged(({ source, dir }) => folderChanged(source, dir));
  void restoreView().finally(() => deckStore.subscribe(saveView));
}

// ---- The view across starts ----
// Panes, split, the source and folder of each pane and how it is sorted come back on the next start
// (in ui.json, like the zone widths).

interface SavedPane {
  source: string;
  dir: string;
  sort: Pane["sort"];
  locked?: boolean;
}
interface SavedView {
  dual: boolean;
  active: Side;
  split: number;
  showHidden: boolean;
  panes: [SavedPane | null, SavedPane | null];
}

function viewOf(s: DeckState): SavedView {
  const one = (p: Pane): SavedPane | null => (p.source && p.dir ? { source: p.source, dir: p.dir, sort: p.sort, locked: p.locked } : null);
  return { dual: s.dual, active: s.active, split: s.split, showHidden: s.panes[0].showHidden, panes: [one(s.panes[0]), one(s.panes[1])] };
}

let lastSaved = "";
let saveTimer: ReturnType<typeof setTimeout> | undefined;
function saveView() {
  const view = JSON.stringify(viewOf(deckStore.get()));
  if (view === lastSaved) return;
  // Dragging the split changes it many times a second: write when it rests
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => {
    lastSaved = view;
    void be.setUiState("view", JSON.parse(view)).catch(() => {});
  }, 400);
}

async function restoreView() {
  const ui = await be.uiState().catch(() => ({}) as Record<string, unknown>);
  const view = ui.view as SavedView | undefined;
  if (!view) return;
  lastSaved = JSON.stringify(view);
  deckStore.set((s) => ({
    ...s,
    dual: !!view.dual,
    active: view.dual && view.active === 1 ? 1 : 0,
    split: typeof view.split === "number" ? view.split : 0.5,
    panes: [0, 1].map((i) => ({ ...s.panes[i], showHidden: !!view.showHidden, sort: view.panes?.[i]?.sort ?? s.panes[i].sort, locked: !!view.panes?.[i]?.locked })) as [Pane, Pane],
  }));
  // Only a source that is gone leaves its pane empty; one that cannot be reached now shows why, with
  // "Try again", and stays remembered
  const known = new Set((await be.sources().catch(() => [])).map((x) => x.id));
  await Promise.all(([0, 1] as Side[]).map((side) => (view.panes?.[side] && known.has(view.panes[side].source) ? restorePane(side, view.panes[side]) : null)));
}

async function restorePane(side: Side, saved: SavedPane) {
  await load(side, saved.source, saved.dir);
  // The folder went away in the meantime: the source's start folder instead
  if (pane(side).error?.kind === "notFound") await openSource(side, saved.source, true);
}

/** The source's name for display. */
export const sourceName = (id: string | null) => (id ? (sourceById(id)?.name ?? id) : "");
