import { type CSSProperties, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { ArrowDownToLine, ChevronRight, File, FilePlus, Flag, Folder, FolderPlus, Link2, LoaderCircle, Lock, LockOpen, RotateCw, SlidersHorizontal } from "lucide-react";
import * as be from "../backend";
import type { CoreError, FileEntry } from "../backend";
import { exactBytes, formatDate, formatSize, shortPath, sizeParts } from "../format";
import { LOCALE, plural, t } from "../i18n";
import * as deck from "../state/deck";
import { type Side, deckStore, sorted } from "../state/deck";
import { sourceById, sourcesStore } from "../state/sources";
import { useStore } from "../state/store";
import { targetAt, targetLabel, targetName, targetPlace, targetsStore, targetUsable, toggleTarget } from "../state/targets";
import { useAppearance } from "../theme";
import { armDrop, carriesFiles, copyText, DRAG_TYPE, dragging, dragMoves, fileUris, runArmedDrop, SEPARATOR, setDragging, showDragLabel, SOURCE_DRAG_TYPE, sourceDragStore, SYSTEM_SOURCE, uiStore, type MenuEntry } from "../state/ui";

/** The row height of the style axis "density" (26, 32 or 40 px), read from the kit's variable. */
function rowHeight(): number {
  const value = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--sx-row"));
  return Number.isFinite(value) && value > 0 ? value : 32;
}

/** A hint of the core, translated (docs/architektur.md: hints are English keys with values). */
export function hintText(e: CoreError): string {
  return e.hint ? t(e.hint.key, e.hint.params) : e.message;
}

/** Where a drop on this pane (or on one of its folders) goes, as the label beside the pointer says. */
function dragOver(e: React.DragEvent, source: string | null, dir: string | null, label: string) {
  if (!source || !dir || !dragging || !carriesFiles(e.dataTransfer)) return false;
  // Not into itself, not where it already is
  if (dragging.source === source && dragging.locators.some((l) => dir === l || dir.startsWith(`${l}/`))) return false;
  e.preventDefault();
  e.stopPropagation();
  const move = dragMoves(e);
  e.dataTransfer.dropEffect = move ? "move" : "copy";
  showDragLabel(`${label}: ${shortPath(dir, 34)}`, move, e.clientX, e.clientY);
  armDrop((what, mv) => {
    // Already here: the same source, or the same local folder reached through another one (a file
    // from another program dropped where it lies)
    const local = !!sourceCaps[source]?.localPaths && (what.source === SYSTEM_SOURCE || !!sourceCaps[what.source]?.localPaths);
    if ((what.source === source || local) && what.locators.every((l) => deck.parentDir(l) === dir)) return;
    if (local && what.locators.some((l) => dir === l || dir.startsWith(`${l}/`))) return;
    deck.transferTo(what, { source, locator: dir }, mv);
  }, move);
  return true;
}

/** The drop the last dragover armed (the same as the label said). */
function drop(e: React.DragEvent) {
  e.preventDefault();
  e.stopPropagation();
  runArmedDrop();
}

/**
 * The segments of the path. When they do not fit, the middle ones go behind "…" (a click lists them)
 * instead of every segment being cut short: the start and the folder you are in stay readable.
 */
function Crumbs({ side, parts, source, sourceName, onType }: { side: Side; parts: string[]; source: string; sourceName: string; onType: () => void }) {
  const row = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  // How many segments after the first are folded into "…"; it counts for this path at this width,
  // anything else starts unfolded again
  const sig = `${parts.join("/")}|${width}`;
  const [fold, setFold] = useState({ sig: "", n: 0 });
  const folded = fold.sig === sig ? fold.n : 0;
  useEffect(() => {
    const el = row.current;
    if (!el) return;
    const watch = new ResizeObserver(() => setWidth(el.clientWidth));
    watch.observe(el);
    return () => watch.disconnect();
  }, []);
  // One more per layout pass until it fits, before anything is painted
  useLayoutEffect(() => {
    const el = row.current;
    if (el && el.scrollWidth > el.clientWidth && folded < parts.length - 2) setFold({ sig, n: folded + 1 });
  }, [folded, parts.length, sig]);
  const path = (i: number) => `/${parts.slice(0, i + 1).join("/")}`;
  const hidden = parts.slice(1, 1 + folded).map((_, j) => path(1 + j));
  const shown = parts.map((part, i) => ({ part, i })).filter(({ i }) => i === 0 || i > folded);
  const crumb = (part: string, i: number) => {
    const at = path(i);
    const last = i === parts.length - 1;
    return (
      // The folder you are in is cut short only when nothing is left to fold
      <span key={at} className={`flex items-center ${last && folded >= parts.length - 2 ? "min-w-0" : "shrink-0"}`}>
        {i > 0 && <ChevronRight size={13} className="shrink-0 text-ink-3" aria-hidden />}
        <button
          type="button"
          title={at}
          onClick={() => deck.navigate(side, at)}
          onDragOver={(e) => dragOver(e, source, at, sourceName)}
          onDrop={drop}
          className={`truncate rounded-sx-s px-1 whitespace-nowrap hover:bg-hover ${last ? "text-ink" : "text-ink-2"}`}
        >
          {part}
        </button>
      </span>
    );
  };
  return (
    <div ref={row} className="ml-1 flex min-w-0 flex-1 cursor-text items-center overflow-hidden" onClick={(e) => e.target === e.currentTarget && onType()}>
      <button type="button" className="shrink-0 rounded-sx-s px-1 text-ink-3 hover:bg-hover hover:text-ink" onClick={() => deck.navigate(side, "/")}>
        /
      </button>
      {shown.map(({ part, i }) =>
        i === 0 && folded > 0 ? (
          <span key="fold" className="flex shrink-0 items-center">
            {crumb(part, 0)}
            <ChevronRight size={13} className="shrink-0 text-ink-3" aria-hidden />
            <button
              type="button"
              title={t("Show the folders in between")}
              aria-label={t("Show the folders in between")}
              onClick={(e) => {
                const r = e.currentTarget.getBoundingClientRect();
                const items = hidden.map((at) => ({ label: at.slice(at.lastIndexOf("/") + 1), run: () => deck.navigate(side, at) }));
                uiStore.set((u) => ({ ...u, menu: { x: r.left, y: r.bottom + 4, items } }));
              }}
              className="shrink-0 rounded-sx-s px-1 text-ink-3 hover:bg-hover hover:text-ink"
            >
              …
            </button>
          </span>
        ) : (
          crumb(part, i)
        ),
      )}
    </div>
  );
}

/** The editable path bar: segments to click; a click on the free space (or Ctrl+L) types a path. */
function PathBar({ side, active, extra }: { side: Side; active: boolean; extra?: React.ReactNode }) {
  const p = useStore(deckStore).panes[side];
  const [typing, setTyping] = useState(false);
  const [text, setText] = useState("");
  useEffect(() => {
    const open = (e: Event) => {
      if ((e as CustomEvent<Side>).detail === side && p.dir) {
        setText(p.dir);
        setTyping(true);
      }
    };
    window.addEventListener("filedeck:path", open);
    return () => window.removeEventListener("filedeck:path", open);
  }, [side, p.dir]);
  const source = p.source ? sourceById(p.source) : undefined;
  useStore(targetsStore);
  const here = p.source && p.dir ? targetAt(p.source, p.dir) : undefined;
  if (!p.source) return <div className="flex h-10 shrink-0 items-center justify-end border-b border-line px-3">{extra}</div>;
  const parts = (p.dir ?? "").split("/").filter(Boolean);
  return (
    <div
      className="relative flex h-10 shrink-0 items-center gap-1 border-b border-line px-3 text-sm"
      onContextMenu={(e) => {
        if (typing || !p.dir) return;
        e.preventDefault();
        const dir = p.dir;
        const items: MenuEntry[] = [{ label: t("Copy path"), run: () => void copyText(dir) }, ...folderItems(p.source!, dir)];
        uiStore.set((u) => ({ ...u, menu: { x: e.clientX, y: e.clientY, items } }));
      }}
    >
      {/* The lock belongs to the source it holds (D27), so it stands before its name */}
      <button
        type="button"
        aria-pressed={p.locked}
        title={p.locked ? t("Locked to this source: click to unlock") : t("Lock to this source")}
        aria-label={p.locked ? t("Locked to this source: click to unlock") : t("Lock to this source")}
        onClick={() => deck.toggleLock(side)}
        className={`-ml-1 shrink-0 rounded-sx-m p-1 hover:bg-hover hover:text-ink ${p.locked ? "text-accent-ink" : "text-ink-3"}`}
      >
        {p.locked ? <Lock size={15} aria-hidden /> : <LockOpen size={15} aria-hidden />}
      </button>
      <span className="shrink-0 font-medium text-ink">{source?.name ?? p.source}</span>
      {typing ? (
        <input
          autoFocus
          value={text}
          aria-label={t("Path")}
          onChange={(e) => setText(e.target.value)}
          onBlur={() => setTyping(false)}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              deck.navigate(side, text.trim() || "/", true);
              setTyping(false);
            } else if (e.key === "Escape") setTyping(false);
            e.stopPropagation();
          }}
          className="ml-2 min-w-0 flex-1 rounded-sx-s border border-line bg-field px-2 py-0.5 font-mono text-[13px] text-ink outline-none focus:border-accent"
        />
      ) : (
        <Crumbs side={side} parts={parts} source={p.source} sourceName={source?.name ?? ""} onType={() => (setText(p.dir ?? "/"), setTyping(true))} />
      )}
      {here && !typing && (
        <button
          type="button"
          title={`${t("Target")}: ${targetName(here)} · ${t("click to remove")}`}
          aria-label={t("Remove from targets")}
          onClick={() => toggleTarget(here.source, here.path)}
          className="shrink-0 rounded-sx-m p-1 text-accent-ink hover:bg-hover"
        >
          <Flag size={14} aria-hidden />
        </button>
      )}
      <button type="button" title={t("New folder")} aria-label={t("New folder")} onClick={() => deck.startMkdir(side)} className="rounded-sx-m p-1 text-ink-3 hover:bg-hover hover:text-ink">
        <FolderPlus size={15} aria-hidden />
      </button>
      <button type="button" title={t("New file")} aria-label={t("New file")} onClick={() => deck.startMkfile(side)} className="rounded-sx-m p-1 text-ink-3 hover:bg-hover hover:text-ink">
        <FilePlus size={15} aria-hidden />
      </button>
      <div className="mx-1 h-4 w-px bg-line" />
      <button type="button" title={t("Reload")} aria-label={t("Reload")} onClick={() => deck.reload(side)} className="rounded-sx-m p-1 text-ink-3 hover:bg-hover hover:text-ink">
        <RotateCw size={15} aria-hidden />
      </button>
      {extra}
      {/* The active pane: the accent runs along the foot of the path bar and fades out into the rim, no solid bar of its own */}
      {active && <span aria-hidden className="fd-active-line pointer-events-none absolute inset-x-0 -bottom-px h-0.5" />}
    </div>
  );
}

/** A name field in a row: rename or new folder. Enter keeps, Esc drops; a problem shows below. */
function NameField({ side, initial }: { side: Side; initial: string }) {
  const [value, setValue] = useState(initial);
  const [problem, setProblem] = useState<string | null>(null);
  const ref = useRef<HTMLInputElement>(null);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    el.focus();
    // The name without its extension is selected, as in file managers
    const dot = initial.lastIndexOf(".");
    el.setSelectionRange(0, dot > 0 ? dot : initial.length);
  }, [initial]);
  return (
    <span className="relative min-w-0 flex-1">
      <input
        ref={ref}
        value={value}
        aria-label={t("Name")}
        onChange={(e) => {
          setValue(e.target.value);
          setProblem(null);
        }}
        onKeyDown={async (e) => {
          e.stopPropagation();
          if (e.key === "Escape") deck.stopEditing(side);
          if (e.key === "Enter") {
            // The list keeps the keyboard once the field is gone
            const list = ref.current?.closest<HTMLElement>("[role=listbox]");
            const err = await deck.commitEdit(side, value);
            if (err) setProblem(hintText(err));
            else list?.focus();
          }
        }}
        onBlur={() => !problem && !deck.pane(side).editing?.pending && deck.stopEditing(side)}
        className="w-full rounded-sx-s border border-accent bg-field px-1 py-0 text-sm text-ink outline-none"
      />
      {problem && <span className="absolute top-full left-0 z-10 mt-1 rounded-sx-s bg-overlay px-2 py-1 text-xs whitespace-nowrap text-danger fd-float">{problem}</span>}
    </span>
  );
}

/** The tooltip of a row: the whole name, then size and exact time, then why it cannot be moved. */
function rowDetails(e: FileEntry): string {
  const lines = [e.flags.nameUnreadable ? t("(name not readable)") : e.name];
  const facts = [
    be.isDirLike(e) ? t("Folder") : e.size != null ? `${formatSize(e.size, e.flags.sizeEstimated)} (${exactBytes(e.size)})` : null,
    e.modified ? new Date(e.modified).toLocaleString(LOCALE) : null,
  ];
  if (facts.some(Boolean)) lines.push(facts.filter(Boolean).join(" · "));
  if (e.flags.sameName) lines.push(t("Several files here have this name: FileDeck cannot tell them apart and leaves them alone."));
  else if (e.flags.notTransferable) lines.push(t("A document of the cloud service: open it in the browser; it is not copied."));
  return lines.join("\n");
}

function icon(e: FileEntry) {
  if (e.kind.type === "symlink") return <Link2 size={15} className="shrink-0 text-ink-3" aria-hidden />;
  if (be.isDirLike(e)) return <Folder size={15} className="shrink-0 text-ink-2" aria-hidden />;
  return <File size={15} className="shrink-0 text-ink-3" aria-hidden />;
}

function rowMenu(side: Side, e: FileEntry, x: number, y: number) {
  const items = deck.targets(side);
  const two = deckStore.get().dual && deck.pane(deck.other(side)).source;
  const permanentOnly = !(sourceCaps[deck.pane(side).source ?? ""]?.trash ?? true);
  uiStore.set((u) => ({
    ...u,
    menu: {
      x,
      y,
      items: [
        { label: be.isDirLike(e) ? t("Open") : t("View"), keys: "F3", run: () => void deck.activate(side, e, "view") },
        ...(be.isDirLike(e)
          ? []
          : [
              { label: t("Edit"), keys: "F4", run: () => void deck.activate(side, e, "edit") },
              { label: t("View with …"), run: () => uiStore.set((u) => ({ ...u, openWith: { side, entry: e, role: "view" as const } })) },
              { label: t("Edit with …"), run: () => uiStore.set((u) => ({ ...u, openWith: { side, entry: e, role: "edit" as const } })) },
            ]),
        { label: t("Rename"), keys: "F2", disabled: e.flags.nameUnreadable, run: () => deck.startRename(side) },
        { label: t("Copy path"), run: () => void copyText(items.map((i) => i.locator).join("\n")) },
        ...(be.isDirLike(e) && deck.pane(side).source ? folderItems(deck.pane(side).source!, e.locator) : []),
        SEPARATOR,
        { label: t("New folder"), keys: "F7", run: () => deck.startMkdir(side) },
        { label: t("New file"), run: () => deck.startMkfile(side) },
        SEPARATOR,
        { label: t("Copy to the other pane"), keys: "F5", disabled: !two, run: () => askTransfer(side, false) },
        sendItem(side, false),
        SEPARATOR,
        { label: t("Move to the other pane"), keys: "F6", disabled: !two, run: () => askTransfer(side, true) },
        sendItem(side, true),
        SEPARATOR,
        {
          label: permanentOnly ? t("Delete for good") : t("Move to trash"),
          keys: "Del",
          danger: true,
          run: () => uiStore.set((s) => ({ ...s, confirmDelete: { side, items, permanent: permanentOnly } })),
        },
        ...(permanentOnly ? [] : [{ label: t("Delete for good"), keys: "Shift+Del", danger: true, run: () => uiStore.set((s) => ({ ...s, confirmDelete: { side, items, permanent: true } })) }]),
      ],
    },
  }));
}

/**
 * "Copy to … / Move to …": with targets (D48) a submenu of them and, last, the picker for any other
 * folder; without targets just the picker. A target is greyed where the entries already are.
 */
function sendItem(side: Side, move: boolean): MenuEntry {
  const picker = () => uiStore.set((s) => ({ ...s, picker: { side, move } }));
  // Hidden targets stay out of the menus too: hiding is the user's "not now"
  const list = targetsStore.get().filter((x) => !x.hidden);
  const keys = move ? "Shift+F6" : "Shift+F5";
  if (!list.length) return { label: move ? t("Move to …") : t("Copy to …"), keys, run: picker };
  const p = deck.pane(side);
  return {
    label: move ? t("Move to") : t("Copy to"),
    items: [
      ...list.map((x) => ({
        label: targetLabel(x),
        icon: <Flag size={13} className="shrink-0 text-accent-ink" aria-hidden />,
        title: targetPlace(x),
        disabled: !targetUsable(x) || (x.source === p.source && x.path === p.dir),
        run: () => deck.sendToTarget(side, x, move),
      })),
      SEPARATOR,
      { label: t("Other folder …"), keys, run: picker },
    ],
  };
}

/** Kept in the deck's state; still offered here for the dialogs. */
export const sourceCaps = deck.sourceCaps;

/** Statistics for every folder; "Open in file manager" and "Terminal here" where the source can (D28). */
function folderItems(source: string, dir: string): MenuEntry[] {
  const caps = sourceCaps[source];
  const fail = (e: unknown) => uiStore.set((u) => ({ ...u, notice: hintText(e as CoreError) }));
  const items: MenuEntry[] = [
    { label: t("Folder statistics"), run: () => uiStore.set((u) => ({ ...u, stats: { source, dir } })) },
    // A label that says what happens, not a switch or a flag: either would push the whole menu right
    { label: targetAt(source, dir) ? t("Remove from targets") : t("Mark as target"), run: () => toggleTarget(source, dir) },
  ];
  if (caps?.localPaths) items.push({ label: t("Open in file manager"), run: () => void be.openInFileManager(source, dir).catch(fail) });
  if (caps?.terminal) items.push({ label: t("Open terminal here"), run: () => void be.openTerminal(source, dir).catch(fail) });
  return items;
}

/** Ctrl+N: the menu "New" at the top of the pane (folder or empty file, D35). */
export function newMenu(side: Side) {
  const p = deck.pane(side);
  if (!p.source || !p.dir) return;
  const r = document.querySelector<HTMLElement>(`[data-pane="${side}"]`)?.getBoundingClientRect();
  uiStore.set((u) => ({
    ...u,
    menu: {
      x: (r?.left ?? 0) + 24,
      y: (r?.top ?? 0) + 24,
      items: [
        { label: t("New folder"), keys: "F7", run: () => deck.startMkdir(side) },
        { label: t("New file"), run: () => deck.startMkfile(side) },
      ],
    },
  }));
}

/** F5 / F6: says where it goes; Enter starts it (D35). */
export function askTransfer(side: Side, move: boolean) {
  const to = deck.pane(deck.other(side));
  if (!to.source || !to.dir || deck.targets(side).length === 0) return;
  const label = `${sourceById(to.source)?.name ?? to.source}: ${shortPath(to.dir, 40)}`;
  uiStore.set((u) => ({ ...u, confirmTransfer: { side, move, label } }));
}

/** Whole seconds since `since` (ms), counted up once a second. */
function useSeconds(since: number) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const id = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(id);
  }, []);
  return Math.max(0, Math.round((now - since) / 1000));
}

/** What a folder says that loads slowly: where, how many entries came so far, how long it takes. After
 *  ten seconds it also says that the wait is the server's, so it does not look like a hang of the app. */
function LoadNote({ text, since, loaded, onCancel }: { text: string; since: number; loaded: number; onCancel: () => void }) {
  const secs = useSeconds(since);
  const parts = [text, ...(loaded > 0 ? [plural(loaded, "item")] : []), t("{s} s", { s: secs })];
  return (
    <div role="status" className="sticky top-0 z-10 bg-panel px-3 py-2 text-xs text-ink-2">
      <div className="flex items-center justify-between gap-3">
        <span>{parts.join(" · ")}</span>
        <button type="button" className="text-ink-3 hover:text-ink" onClick={onCancel}>
          {t("Cancel")}
        </button>
      </div>
      {secs >= 10 && <p className="mt-1 text-ink-3">{t("Still waiting for the server. Cloud services sometimes slow requests down.")}</p>}
    </div>
  );
}

/** The copy of a remote file for "open with": how far it is, and a way to stop it. Appears after a
 *  second, so quick copies do not flash; the file's row shows the same from the first quarter second. */
function FetchNote({ id, f }: { id: string; f: deck.Fetching }) {
  const secs = useSeconds(f.since);
  if (secs < 1) return null;
  const known = f.total != null && f.total > 0;
  const launching = f.phase === "launching";
  const size = launching || f.done === 0 ? "" : known ? t("{done} of {total}", { done: formatSize(f.done), total: formatSize(f.total) }) : formatSize(f.done);
  return (
    <div role="status" className="sticky top-0 z-10 bg-panel px-3 py-2 text-xs text-ink-2">
      <div className="flex items-center justify-between gap-3">
        <span className="min-w-0 truncate">{[launching ? t("Opening {name} …", { name: f.name }) : t("Downloading {name} …", { name: f.name }), size].filter(Boolean).join(" · ")}</span>
        {!launching && (
          <button type="button" className="shrink-0 text-ink-3 hover:text-ink" onClick={() => deck.cancelOpen(id)}>
            {t("Cancel")}
          </button>
        )}
      </div>
      <div className="relative mt-1.5 h-0.5 overflow-hidden rounded bg-line">
        {known && !launching ? (
          <div className="h-full bg-info transition-[width] duration-150" style={{ width: `${Math.min(100, Math.round((f.done / f.total!) * 100))}%` }} />
        ) : (
          <span className="fd-fetch-bar" aria-hidden />
        )}
      </div>
    </div>
  );
}

/**
 * Where a source dragged from the source bar would open (D40). A single pane offers both sides: its
 * right half opens the second pane, as the middle click does.
 */
function SourceDrop({ zones }: { zones: Side[] }) {
  const [over, setOver] = useState<Side | null>(null);
  return (
    <div className="absolute inset-0 z-30 flex gap-2 p-2">
      {zones.map((z) => (
        <div
          key={z}
          onDragOver={(e) => {
            if (!e.dataTransfer.types.includes(SOURCE_DRAG_TYPE)) return;
            e.preventDefault();
            e.dataTransfer.dropEffect = "link";
            setOver(z);
          }}
          onDragLeave={(e) => !e.currentTarget.contains(e.relatedTarget as Node) && setOver(null)}
          onDrop={(e) => {
            e.preventDefault();
            const id = e.dataTransfer.getData(SOURCE_DRAG_TYPE);
            sourceDragStore.set(null);
            if (id) void deck.openSource(z, id);
          }}
          className={`flex flex-1 items-center justify-center rounded-sx-l border-2 border-dashed text-sm transition-colors ${over === z ? "border-accent bg-accent-soft text-ink" : "border-line-strong bg-base/70 text-ink-3"}`}
        >
          {z === 0 ? t("Open on the left") : t("Open on the right")}
        </div>
      ))}
    </div>
  );
}

/**
 * After a source took this pane's place: a quiet note at the foot of the pane with "Undo" (D40).
 * It stays eight seconds, longer while the pointer rests on it; then the chance is gone (Ctrl+Z too).
 */
function UndoNote({ side }: { side: Side }) {
  const u = useStore(deck.undoStore);
  const [hold, setHold] = useState(false);
  const mine = u && u.side === side ? u : null;
  useEffect(() => {
    if (!mine || hold) return;
    const seq = mine.seq;
    const id = setTimeout(() => deck.undoStore.get()?.seq === seq && deck.undoStore.set(null), 8000);
    return () => clearTimeout(id);
  }, [mine, hold]);
  if (!mine) return null;
  return (
    <div
      role="status"
      onMouseEnter={() => setHold(true)}
      onMouseLeave={() => setHold(false)}
      className="fd-float absolute bottom-3 left-1/2 z-20 flex max-w-[calc(100%-1.5rem)] -translate-x-1/2 items-center gap-3 rounded-sx-m border border-overlay-line bg-overlay py-1 pr-1 pl-3 text-xs text-ink-2"
    >
      <span className="truncate">{t("“{name}” opened", { name: mine.name })}</span>
      <button
        type="button"
        onClick={deck.undoOpen}
        title={t("Back to what this pane showed (Ctrl+Z)")}
        className="shrink-0 rounded-sx-s px-2 py-0.5 font-medium text-accent-ink hover:bg-overlay-hover"
      >
        {t("Undo")}
      </button>
    </div>
  );
}

/** A name on its way to the source (new or renamed): shown at once, marked as waiting (D47). */
function PendingName({ name }: { name: string }) {
  return (
    <span className="flex min-w-0 flex-1 items-center gap-2 text-ink-2" title={t("Waiting for the source …")}>
      <span className="truncate">{name}</span>
      <LoaderCircle size={13} className="shrink-0 animate-spin text-info" aria-label={t("Waiting for the source …")} />
    </span>
  );
}

/** The size column: number and unit apart, so units line up; bigger steps stand out more (D46). */
function SizeCell({ e }: { e: FileEntry }) {
  if (be.isDirLike(e) || e.flags.notTransferable || e.size == null) return <span className="w-24 shrink-0" />;
  const { number, unit, step } = sizeParts(e.size, e.flags.sizeEstimated);
  const tone = step <= 1 ? "text-ink-3" : step === 2 ? "text-ink-2" : "font-semibold text-ink";
  return (
    <span className={`flex w-24 shrink-0 justify-end text-xs tabular-nums ${tone}`}>
      <span className="truncate">{number}</span>
      <span className="w-7 shrink-0 pl-1 text-left">{unit}</span>
    </span>
  );
}

/** The pane's quick settings, at the head of its symbol column (D46). */
function quickMenu(side: Side, x: number, y: number) {
  const view = deck.pane(side).view;
  uiStore.set((u) => ({
    ...u,
    menu: {
      x,
      y,
      items: [
        // Disk usage is an addition to the list, so one switch with a check mark (D24), not a choice of views
        { label: t("Disk usage"), checked: view === "usage", run: () => deck.setView(side, view === "usage" ? "list" : "usage") },
      ],
    },
  }));
}

export function Pane({ side, narrow, extra }: { side: Side; narrow: boolean; extra?: React.ReactNode }) {
  // Rows carry a flag where a folder is a target (D48)
  useStore(targetsStore);
  const state = useStore(deckStore);
  const p = state.panes[side];
  const active = state.active === side;
  const sources = useStore(sourcesStore);
  const busy = useStore(deck.busyStore);
  const sourceDrag = useStore(sourceDragStore);
  const list = useMemo(() => sorted(p), [p]);
  // Disk usage: bars measure against the largest file here (linear, so they show where the space goes)
  const largest = useMemo(() => (p.view === "usage" ? Math.max(0, ...list.map((e) => (be.isDirLike(e) || e.flags.notTransferable ? 0 : (e.size ?? 0)))) : 0), [list, p.view]);
  const appearance = useAppearance();
  const ROW = useMemo(() => rowHeight(), [appearance]); // eslint-disable-line react-hooks/exhaustive-deps
  const scroller = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(800);
  useEffect(() => {
    const el = scroller.current;
    if (!el) return;
    const ro = new ResizeObserver(([entry]) => setWidth(entry.contentRect.width));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  useEffect(() => {
    if (p.source && !sourceCaps[p.source]) void be.sourceCapabilities(p.source).then((c) => (sourceCaps[p.source!] = c)).catch(() => {});
  }, [p.source]);
  const virtual = useVirtualizer({ count: list.length + (deck.isNewRow(p) ? 1 : 0), getScrollElement: () => scroller.current, estimateSize: () => ROW, overscan: 12 });
  // A new density measures every row anew
  useEffect(() => virtual.measure(), [ROW]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    if (active) virtual.scrollToIndex(p.cursor + (deck.isNewRow(p) ? 1 : 0), { align: "auto" });
  }, [p.cursor, active]); // eslint-disable-line react-hooks/exhaustive-deps
  // Columns give way in a narrow pane (D15, step 3)
  const showDate = width >= 420;
  const showSize = width >= 340;
  const label = p.source ? (sourceById(p.source)?.name ?? p.source) : "";
  const status = p.source ? sources.status[p.source] : undefined;
  const needsLogin = p.error?.kind === "authRequired" && p.source?.startsWith("proton");
  const [login, setLogin] = useState<string[] | null>(null);
  const [details, setDetails] = useState(false);
  const [focused, setFocused] = useState(false);

  const header = (key: deck.SortKey, text: string, cls: string) => (
    <button type="button" onClick={() => deck.sortBy(side, key)} className={`truncate text-left hover:text-ink ${cls}`}>
      {text}
      {p.sort.key === key && <span aria-hidden> {p.sort.desc ? "↓" : "↑"}</span>}
    </button>
  );

  return (
    <section
      aria-label={label || t("Deck")}
      data-area={`pane${side}`}
      className={`relative flex h-full min-w-0 flex-1 flex-col bg-base ${narrow ? "" : ""}`}
      onMouseDown={() => deck.setActive(side)}
    >
      {sourceDrag && <SourceDrop zones={!state.dual && side === 0 ? [0, 1] : [side]} />}
      <UndoNote side={side} />
      <PathBar side={side} active={active && state.dual} extra={extra} />
      <div className={`h-0.5 shrink-0 ${p.loading ? "animate-pulse bg-info" : ""}`} />
      {p.source && (
        <div className="flex h-7 shrink-0 items-center gap-3 border-b border-line px-3 text-[11px] font-semibold tracking-wider text-ink-3 uppercase">
          <button
            type="button"
            title={t("Quick settings")}
            aria-label={t("Quick settings")}
            onClick={(e) => {
              const r = e.currentTarget.getBoundingClientRect();
              quickMenu(side, r.left, r.bottom + 2);
            }}
            className={`-mx-0.5 flex w-5 shrink-0 justify-center rounded-sx-s py-0.5 hover:bg-hover hover:text-ink ${p.view !== "list" ? "text-accent-ink" : ""}`}
          >
            <SlidersHorizontal size={13} aria-hidden />
          </button>
          {header("name", t("Name"), "flex-1")}
          {showSize && header("size", t("Size"), "w-24 pr-7 text-right")}
          {showDate && header("modified", t("Modified"), "w-24 text-right")}
        </div>
      )}
      <div
        ref={scroller}
        tabIndex={0}
        role="listbox"
        aria-multiselectable
        aria-label={label}
        data-pane={side}
        onFocus={() => {
          deck.setActive(side);
          setFocused(true);
        }}
        onBlur={() => setFocused(false)}
        onDragOver={(e) => dragOver(e, p.source, p.dir, label)}
        onDragLeave={() => uiStore.set((u) => ({ ...u, dragLabel: null }))}
        onDrop={drop}
        onContextMenu={(e) => {
          if (e.target === e.currentTarget && p.dir) {
            e.preventDefault();
            uiStore.set((u) => ({
              ...u,
              menu: {
                x: e.clientX,
                y: e.clientY,
                items: [
                  { label: t("New folder"), keys: "F7", run: () => deck.startMkdir(side) },
                  { label: t("New file"), run: () => deck.startMkfile(side) },
                  SEPARATOR,
                  { label: t("Paste"), keys: "Ctrl+V", run: () => deck.paste({ source: p.source!, locator: p.dir! }) },
                  { label: t("Reload"), run: () => deck.reload(side) },
                  ...(() => {
                    const more = folderItems(p.source!, p.dir!);
                    return more.length ? [SEPARATOR, ...more] : [];
                  })(),
                ],
              },
            }));
          }
        }}
        className="relative min-h-0 flex-1 overflow-auto outline-none"
      >
        {!p.source && <p className="p-8 text-center text-sm text-ink-3">{t("Open a source in the source bar to see its files here.")}</p>}
        {p.source && p.error && (
          <div className="p-6 text-sm">
            <p className="text-danger">{hintText(p.error)}</p>
            {p.error.hint && (
              <button type="button" className="mt-1 text-xs text-ink-3 underline-offset-2 hover:underline" onClick={() => setDetails(!details)}>
                {details ? t("Fewer details") : t("Details")}
              </button>
            )}
            {details && <pre className="mt-2 font-mono text-xs whitespace-pre-wrap text-ink-3">{p.error.message}</pre>}
            <div className="mt-3 flex gap-2">
              {needsLogin ? (
                <button
                  type="button"
                  className="rounded-sx-m bg-accent-fill px-3 py-1.5 text-on-accent"
                  onClick={async () => {
                    setLogin([]);
                    await be.protonLogin((line) => setLogin((l) => [...(l ?? []), line])).catch(() => {});
                    setLogin(null);
                    deck.reload(side);
                  }}
                >
                  {t("Sign in to Proton Drive")}
                </button>
              ) : (
                <button type="button" className="rounded-sx-m border border-line px-3 py-1.5 text-ink hover:bg-hover" onClick={() => (p.dir ? deck.reload(side) : void deck.openSource(side, p.source!))}>
                  {t("Try again")}
                </button>
              )}
            </div>
            {login && (
              <div className="mt-3 rounded-sx-m bg-panel p-3 font-mono text-xs text-ink-2">
                <p className="mb-1 font-sans text-ink-3">{t("The browser opens for the sign-in. FileDeck waits until it is done.")}</p>
                {login.map((l, i) => (
                  <p key={i}>{l}</p>
                ))}
              </div>
            )}
          </div>
        )}
        {p.source && !p.error && p.slow && (
          <LoadNote
            text={status?.state === "connecting" ? t("Connecting to {name} …", { name: label }) : t("Loading {path} …", { path: shortPath(p.dir ?? "", 40) })}
            since={p.since}
            loaded={p.loaded}
            onCancel={() => deck.cancelLoad(side)}
          />
        )}
        {Object.entries(busy)
          .filter(([, f]) => f.side === side)
          .map(([id, f]) => (
            <FetchNote key={id} id={id} f={f} />
          ))}
        {p.source && !p.error && p.loading && !p.slow && p.entries.length === 0 && (
          <p role="status" className="flex items-center gap-2 px-3 py-2 text-xs text-ink-3">
            <LoaderCircle size={13} className="animate-spin text-info" aria-hidden />
            {t("Loading {path} …", { path: shortPath(p.dir ?? "", 40) })}
          </p>
        )}
        {p.source && !p.error && !p.loading && list.length === 0 && !deck.isNewRow(p) && (
          <p className="p-8 text-center text-sm text-ink-3">{p.entries.length ? t("Only hidden files here.") : t("This folder is empty.")}</p>
        )}
        {/* The rows are dimmed while the folder loads again; the notes above them are not, they explain the wait */}
        {list.length > 0 || deck.isNewRow(p) ? (
          <div style={{ height: virtual.getTotalSize() }} className={`relative ${p.loading && p.entries.length ? "opacity-60" : ""}`}>
            {virtual.getVirtualItems().map((v) => {
              const mkdirRow = deck.isNewRow(p);
              if (mkdirRow && v.index === 0) {
                return (
                  <div key="new" style={{ top: v.start, height: ROW }} className="absolute inset-x-0 flex items-center gap-3 px-3">
                    {p.editing?.kind === "mkfile" ? <File size={15} className="shrink-0 text-ink-3" aria-hidden /> : <Folder size={15} className="shrink-0 text-ink-2" aria-hidden />}
                    {p.editing?.pending ? (
                      <PendingName name={p.editing.pending} />
                    ) : (
                      <NameField side={side} initial={p.editing?.kind === "mkfile" ? `${t("New file")}.txt` : t("New folder")} />
                    )}
                  </div>
                );
              }
              const index = v.index - (mkdirRow ? 1 : 0);
              const e = list[index];
              const selected = p.selected.includes(e.locator);
              // The keyboard's place, only where it differs from the selection (the selection's
              // tone says the rest) and only while this pane has the focus: calm on open and on click
              const cursor = focused && p.cursor === index && !selected;
              const renaming = p.editing?.kind === "rename" && p.editing.locator === e.locator;
              const fetch = busy[deck.busyKey(p.source!, e.locator)];
              const fetching = !!fetch;
              const known = fetch?.phase === "downloading" && fetch.total ? Math.min(100, Math.round((fetch.done / fetch.total) * 100)) : null;
              return (
                <div
                  key={e.locator}
                  role="option"
                  aria-selected={selected}
                  draggable={!renaming}
                  style={{ top: v.start, height: ROW }}
                  aria-busy={fetching || undefined}
                  title={fetching ? (fetch.phase === "launching" ? t("Opening {name} …", { name: e.name }) : t("Downloading to open …")) : rowDetails(e)}
                  onClick={(ev) => deck.select(side, index, ev.shiftKey ? "range" : ev.ctrlKey || ev.metaKey ? "toggle" : "only")}
                  onDoubleClick={() => void deck.activate(side, e, "view")}
                  onMouseDown={(ev) => ev.button === 1 && ev.preventDefault()}
                  onAuxClick={(ev) => ev.button === 1 && void deck.activate(side, e, "edit")}
                  onContextMenu={(ev) => {
                    ev.preventDefault();
                    if (!selected) deck.select(side, index, "only");
                    rowMenu(side, e, ev.clientX, ev.clientY);
                  }}
                  onDragStart={(ev) => {
                    if (!selected) deck.select(side, index, "only");
                    const locators = selected ? p.selected : [e.locator];
                    setDragging({ source: p.source!, locators });
                    ev.dataTransfer.setData(DRAG_TYPE, JSON.stringify({ source: p.source, locators }));
                    // Local entries carry their paths, so other programs (Nemo) take them too (D45)
                    if (sourceCaps[p.source!]?.localPaths) ev.dataTransfer.setData("text/uri-list", fileUris(locators));
                    ev.dataTransfer.effectAllowed = "copyMove";
                  }}
                  onDragEnd={() => {
                    setDragging(null);
                    uiStore.set((u) => ({ ...u, dragLabel: null }));
                  }}
                  onDragOver={(ev) => be.isDirLike(e) && !selected && dragOver(ev, p.source, e.locator, label)}
                  onDrop={(ev) => be.isDirLike(e) && !selected && drop(ev)}
                  className={`absolute inset-x-0 flex cursor-default items-center gap-3 px-3 text-sm select-none ${selected ? "bg-selection" : "hover:bg-hover"} ${cursor ? "outline outline-1 -outline-offset-1 outline-line-strong" : ""} ${e.flags.notTransferable ? "text-ink-3" : "text-ink"}`}
                >
                  {fetching ? <ArrowDownToLine size={15} className="fd-fetch-icon shrink-0 text-info" aria-hidden /> : icon(e)}
                  {fetching && <span className={`fd-fetch-bar ${known != null ? "fd-fetch-bar--known" : ""}`} style={known != null ? ({ "--fd-progress": `${known}%` } as CSSProperties) : undefined} aria-hidden />}
                  {renaming && p.editing?.pending ? (
                    <PendingName name={p.editing.pending} />
                  ) : renaming ? (
                    <NameField side={side} initial={e.name} />
                  ) : (
                    <span className="relative flex min-w-0 flex-1 items-center self-stretch">
                      {largest > 0 && !be.isDirLike(e) && (e.size ?? 0) > 0 && (
                        <span
                          aria-hidden
                          className="fd-usage-bar absolute inset-y-[22%] left-0 rounded-sx-s"
                          style={{ width: `max(3px, ${((e.size ?? 0) / largest) * 100}%)` }}
                        />
                      )}
                      <span className={`relative min-w-0 truncate ${e.flags.nameUnreadable ? "text-ink-3 italic" : ""}`}>
                        {e.flags.nameUnreadable ? t("(name not readable)") : e.name}
                      </span>
                      {be.isDirLike(e) && targetAt(p.source!, e.locator) && (
                        <span className="relative ml-1.5 shrink-0 text-accent-ink" title={`${t("Target")}: ${targetName(targetAt(p.source!, e.locator)!)}`}>
                          <Flag size={12} aria-label={t("Target")} />
                        </span>
                      )}
                    </span>
                  )}
                  {showSize && <SizeCell e={e} />}
                  {showDate && <span className="w-24 shrink-0 text-right text-xs text-ink-3 tabular-nums">{formatDate(e.modified)}</span>}
                </div>
              );
            })}
          </div>
        ) : null}
      </div>
    </section>
  );
}
