import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { ArrowDownToLine, ChevronRight, Eye, EyeOff, File, Folder, FolderPlus, Link2, RotateCw } from "lucide-react";
import * as be from "../backend";
import type { CoreError, FileEntry } from "../backend";
import { formatDate, formatSize, shortPath } from "../format";
import { t } from "../i18n";
import * as deck from "../state/deck";
import { type Side, deckStore, sorted } from "../state/deck";
import { sourceById, sourcesStore } from "../state/sources";
import { useStore } from "../state/store";
import { useAppearance } from "../theme";
import { DRAG_TYPE, dragging, setDragging, uiStore } from "../state/ui";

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
  if (!source || !dir || !e.dataTransfer.types.includes(DRAG_TYPE)) return false;
  // Not into itself, not where it already is
  if (dragging && dragging.source === source && dragging.locators.some((l) => dir === l || dir.startsWith(`${l}/`))) return false;
  e.preventDefault();
  e.stopPropagation();
  e.dataTransfer.dropEffect = e.shiftKey ? "move" : "copy";
  const text = t(e.shiftKey ? "Move to {target}" : "Copy to {target}", { target: `${label}: ${shortPath(dir, 34)}` });
  uiStore.set((u) => ({ ...u, dragLabel: { text, x: e.clientX, y: e.clientY } }));
  return true;
}

function drop(e: React.DragEvent, source: string | null, dir: string | null) {
  e.preventDefault();
  e.stopPropagation();
  uiStore.set((u) => ({ ...u, dragLabel: null }));
  if (!source || !dir || !dragging) return;
  if (dragging.source === source && dragging.locators.every((l) => deck.parentDir(l) === dir)) return; // already here
  deck.transferTo(dragging, { source, locator: dir }, e.shiftKey);
  setDragging(null);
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
    window.addEventListener("quaideck:path", open);
    return () => window.removeEventListener("quaideck:path", open);
  }, [side, p.dir]);
  const source = p.source ? sourceById(p.source) : undefined;
  if (!p.source) return <div className="flex h-10 shrink-0 items-center justify-end border-b border-line px-3">{extra}</div>;
  const parts = (p.dir ?? "").split("/").filter(Boolean);
  return (
    <div className={`flex h-10 shrink-0 items-center gap-1 border-b px-3 text-sm ${active ? "border-b-accent" : "border-line"}`} style={active ? { borderBottomWidth: 2 } : undefined}>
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
              deck.navigate(side, text.trim() || "/");
              setTyping(false);
            } else if (e.key === "Escape") setTyping(false);
            e.stopPropagation();
          }}
          className="ml-2 min-w-0 flex-1 rounded-sx-s border border-line bg-field px-2 py-0.5 font-mono text-[13px] text-ink outline-none focus:border-accent"
        />
      ) : (
        <div className="ml-1 flex min-w-0 flex-1 cursor-text items-center overflow-hidden" onClick={(e) => e.target === e.currentTarget && (setText(p.dir ?? "/"), setTyping(true))}>
          <button type="button" className="shrink-0 rounded-sx-s px-1 text-ink-3 hover:bg-hover hover:text-ink" onClick={() => deck.navigate(side, "/")}>
            /
          </button>
          {parts.map((part, i) => {
            const path = `/${parts.slice(0, i + 1).join("/")}`;
            const last = i === parts.length - 1;
            return (
              <span key={path} className={`flex min-w-0 items-center ${last ? "shrink-0" : "shrink"}`}>
                {i > 0 && <ChevronRight size={13} className="shrink-0 text-ink-3" aria-hidden />}
                <button
                  type="button"
                  onClick={() => deck.navigate(side, path)}
                  onDragOver={(e) => dragOver(e, p.source, path, source?.name ?? "")}
                  onDrop={(e) => drop(e, p.source, path)}
                  className={`truncate rounded-sx-s px-1 hover:bg-hover ${last ? "text-ink" : "text-ink-2"}`}
                >
                  {part}
                </button>
              </span>
            );
          })}
        </div>
      )}
      <button type="button" title={t("New folder")} aria-label={t("New folder")} onClick={() => deck.startMkdir(side)} className="rounded-sx-m p-1 text-ink-3 hover:bg-hover hover:text-ink">
        <FolderPlus size={15} aria-hidden />
      </button>
      <button
        type="button"
        title={p.showHidden ? t("Hide hidden files") : t("Show hidden files")}
        aria-label={p.showHidden ? t("Hide hidden files") : t("Show hidden files")}
        onClick={() => deck.toggleHidden(side)}
        className="rounded-sx-m p-1 text-ink-3 hover:bg-hover hover:text-ink"
      >
        {p.showHidden ? <EyeOff size={15} aria-hidden /> : <Eye size={15} aria-hidden />}
      </button>
      <button type="button" title={t("Reload")} aria-label={t("Reload")} onClick={() => deck.reload(side)} className="rounded-sx-m p-1 text-ink-3 hover:bg-hover hover:text-ink">
        <RotateCw size={15} aria-hidden />
      </button>
      {extra}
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
            const err = await deck.commitEdit(side, value);
            if (err) setProblem(hintText(err));
          }
        }}
        onBlur={() => !problem && deck.stopEditing(side)}
        className="w-full rounded-sx-s border border-accent bg-field px-1 py-0 text-sm text-ink outline-none"
      />
      {problem && <span className="absolute top-full left-0 z-10 mt-1 rounded-sx-s bg-overlay px-2 py-1 text-xs whitespace-nowrap text-danger qd-float">{problem}</span>}
    </span>
  );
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
        { label: t("Open"), keys: "Enter", run: () => void deck.activate(side, e) },
        { label: t("Rename"), keys: "F2", disabled: e.flags.nameUnreadable, run: () => deck.startRename(side) },
        { label: t("New folder"), keys: "F7", run: () => deck.startMkdir(side) },
        { label: t("Copy to the other pane"), keys: "F5", disabled: !two, run: () => askTransfer(side, false) },
        { label: t("Move to the other pane"), keys: "Shift+F5", disabled: !two, run: () => askTransfer(side, true) },
        { label: t("Copy to …"), keys: "Ctrl+Shift+C", run: () => uiStore.set((s) => ({ ...s, picker: { side, move: false } })) },
        { label: t("Move to …"), keys: "Ctrl+Shift+X", run: () => uiStore.set((s) => ({ ...s, picker: { side, move: true } })) },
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

/** The capabilities of the sources seen so far (trash or not decides the delete dialog, D8). */
export const sourceCaps: Record<string, be.Capabilities> = {};

/** F5 / Shift+F5: says where it goes; Enter starts it (D14). */
export function askTransfer(side: Side, move: boolean) {
  const to = deck.pane(deck.other(side));
  if (!to.source || !to.dir || deck.targets(side).length === 0) return;
  const label = `${sourceById(to.source)?.name ?? to.source}: ${shortPath(to.dir, 40)}`;
  uiStore.set((u) => ({ ...u, confirmTransfer: { side, move, label } }));
}

export function Pane({ side, narrow, extra }: { side: Side; narrow: boolean; extra?: React.ReactNode }) {
  const state = useStore(deckStore);
  const p = state.panes[side];
  const active = state.active === side;
  const sources = useStore(sourcesStore);
  const busy = useStore(deck.busyStore);
  const list = useMemo(() => sorted(p), [p]);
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
  const virtual = useVirtualizer({ count: list.length + (p.editing?.kind === "mkdir" ? 1 : 0), getScrollElement: () => scroller.current, estimateSize: () => ROW, overscan: 12 });
  // A new density measures every row anew
  useEffect(() => virtual.measure(), [ROW]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    if (active) virtual.scrollToIndex(p.cursor + (p.editing?.kind === "mkdir" ? 1 : 0), { align: "auto" });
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
      <PathBar side={side} active={active && state.dual} extra={extra} />
      <div className={`h-0.5 shrink-0 ${p.loading ? "animate-pulse bg-info" : ""}`} />
      {p.source && (
        <div className="flex h-7 shrink-0 items-center gap-3 border-b border-line px-3 text-[11px] font-semibold tracking-wider text-ink-3 uppercase">
          <span className="w-4" />
          {header("name", t("Name"), "flex-1")}
          {showSize && header("size", t("Size"), "w-24 text-right")}
          {showDate && header("modified", t("Modified"), "w-32 text-right")}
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
        onDrop={(e) => drop(e, p.source, p.dir)}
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
                  { label: t("Paste"), keys: "Ctrl+V", disabled: !deck.clipboard.get(), run: () => deck.paste({ source: p.source!, locator: p.dir! }) },
                  { label: t("Reload"), run: () => deck.reload(side) },
                ],
              },
            }));
          }
        }}
        className={`relative min-h-0 flex-1 overflow-auto outline-none ${p.loading && p.entries.length ? "opacity-60" : ""}`}
      >
        {!p.source && <p className="p-8 text-center text-sm text-ink-3">{t("Open a source on the Quai to see its files here.")}</p>}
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
                <p className="mb-1 font-sans text-ink-3">{t("The browser opens for the sign-in. QuaiDeck waits until it is done.")}</p>
                {login.map((l, i) => (
                  <p key={i}>{l}</p>
                ))}
              </div>
            )}
          </div>
        )}
        {p.source && !p.error && p.slow && (
          <div className="sticky top-0 z-10 flex items-center justify-between gap-3 bg-panel px-3 py-2 text-xs text-ink-2">
            <span>{status?.state === "connecting" ? t("Connecting to {name} …", { name: label }) : t("Loading {path} …", { path: shortPath(p.dir ?? "", 40) })}</span>
            <button type="button" className="text-ink-3 hover:text-ink" onClick={() => deck.cancelLoad(side)}>
              {t("Cancel")}
            </button>
          </div>
        )}
        {p.source && !p.error && !p.loading && list.length === 0 && p.editing?.kind !== "mkdir" && (
          <p className="p-8 text-center text-sm text-ink-3">{p.entries.length ? t("Only hidden files here.") : t("This folder is empty.")}</p>
        )}
        {list.length > 0 || p.editing?.kind === "mkdir" ? (
          <div style={{ height: virtual.getTotalSize() }} className="relative">
            {virtual.getVirtualItems().map((v) => {
              const mkdirRow = p.editing?.kind === "mkdir";
              if (mkdirRow && v.index === 0) {
                return (
                  <div key="new" style={{ top: v.start, height: ROW }} className="absolute inset-x-0 flex items-center gap-3 px-3">
                    <Folder size={15} className="shrink-0 text-ink-2" aria-hidden />
                    <NameField side={side} initial={t("New folder")} />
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
              const fetching = !!busy[deck.busyKey(p.source!, e.locator)];
              return (
                <div
                  key={e.locator}
                  role="option"
                  aria-selected={selected}
                  draggable={!renaming}
                  style={{ top: v.start, height: ROW }}
                  aria-busy={fetching || undefined}
                  title={
                    fetching
                      ? t("Downloading to open …")
                      : !showSize || !showDate
                        ? `${e.name} · ${formatSize(e.size, e.flags.sizeEstimated)} · ${formatDate(e.modified)}`
                        : undefined
                  }
                  onClick={(ev) => deck.select(side, index, ev.shiftKey ? "range" : ev.ctrlKey || ev.metaKey ? "toggle" : "only")}
                  onDoubleClick={() => void deck.activate(side, e)}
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
                    ev.dataTransfer.effectAllowed = "copyMove";
                  }}
                  onDragEnd={() => {
                    setDragging(null);
                    uiStore.set((u) => ({ ...u, dragLabel: null }));
                  }}
                  onDragOver={(ev) => be.isDirLike(e) && !selected && dragOver(ev, p.source, e.locator, label)}
                  onDrop={(ev) => be.isDirLike(e) && !selected && drop(ev, p.source, e.locator)}
                  className={`absolute inset-x-0 flex cursor-default items-center gap-3 px-3 text-sm select-none ${selected ? "bg-selection" : "hover:bg-hover"} ${cursor ? "outline outline-1 -outline-offset-1 outline-line-strong" : ""} ${e.flags.notTransferable ? "text-ink-3" : "text-ink"}`}
                >
                  {fetching ? <ArrowDownToLine size={15} className="qd-fetch-icon shrink-0 text-info" aria-hidden /> : icon(e)}
                  {fetching && <span className="qd-fetch-bar" aria-hidden />}
                  {renaming ? (
                    <NameField side={side} initial={e.name} />
                  ) : (
                    <span className={`min-w-0 flex-1 truncate ${e.flags.nameUnreadable ? "text-ink-3 italic" : ""}`}>
                      {e.flags.nameUnreadable ? t("(name not readable)") : e.name}
                    </span>
                  )}
                  {showSize && <span className="w-24 shrink-0 text-right text-xs text-ink-3 tabular-nums">{be.isDirLike(e) || e.flags.notTransferable ? "" : formatSize(e.size, e.flags.sizeEstimated)}</span>}
                  {showDate && <span className="w-32 shrink-0 text-right text-xs text-ink-3 tabular-nums">{formatDate(e.modified)}</span>}
                </div>
              );
            })}
          </div>
        ) : null}
      </div>
    </section>
  );
}
