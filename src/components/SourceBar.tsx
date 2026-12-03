import { useRef, useState } from "react";
import { Cloud, Flag, HardDrive, Plus, Server, Settings as Gear, SlidersHorizontal } from "lucide-react";
import * as be from "../backend";
import type { SourceInfo } from "../backend";
import { t } from "../i18n";
import { clipboard, deckStore, openSource, paste, transferTo, type Side } from "../state/deck";
import { dotOf, dropFolderOf, setShowHidden, sourcesStore, type Dot as DotKind } from "../state/sources";
import { store, useStore } from "../state/store";
import { moveTarget, removeTarget, renameTarget, targetName, targetsStore, targetUsable, toggleHideTarget } from "../state/targets";
import { armDrop, carriesFiles, dragging, dragMoves, dragSeq, runArmedDrop, SEPARATOR, showDragLabel, SOURCE_DRAG_TYPE, sourceDragStore, uiStore, type MenuEntry } from "../state/ui";
import { Dot } from "./Dot";
import { shortPath } from "../format";

const GROUPS: { group: be.Group; icon: typeof Server; label: () => string }[] = [
  { group: "local", icon: HardDrive, label: () => t("Local") },
  { group: "server", icon: Server, label: () => t("Servers (SSH)") },
  { group: "cloud", icon: Cloud, label: () => t("Cloud") },
];

/** rclone's type of a remote, as people know the service (the rest as rclone names it). */
function rcloneKind(kind: string): string {
  const known: Record<string, string> = {
    drive: "Google Drive",
    onedrive: "OneDrive",
    dropbox: "Dropbox",
    s3: "S3",
    b2: "Backblaze B2",
    box: "Box",
    pcloud: "pCloud",
    mega: "MEGA",
    webdav: "WebDAV",
    sftp: "SFTP",
    ftp: "FTP",
    smb: "SMB",
    gphotos: "Google Photos",
    protondrive: "Proton Drive",
    crypt: t("encrypted"),
    alias: t("alias"),
  };
  return known[kind] ?? kind;
}

/** When Ctrl+V or Shift+Insert was last pressed in the source bar (see onPaste). */
let pasteKeyAt = 0;

/** What the dot means. "Ready" is the normal state and says nothing worth a tooltip: none for it. */
function dotTitle(kind: DotKind): string | undefined {
  return {
    ok: undefined,
    busy: t("Connecting …"),
    needs: t("Needs you: sign in or confirm"),
    error: t("Not reachable or failed"),
    off: t("Reachable, not connected"),
    unknown: t("Not connected"),
  }[kind];
}

/** Opens a source; the first look takes its "new" away. */
function open(s: SourceInfo, side: 0 | 1) {
  void openSource(side, s.id);
  if (s.new) void be.markSeen([s.id]);
}

/**
 * A name of one's own makes sense for servers, remotes, bookmarks and drives. Home and the standard
 * folders (Desktop, Downloads …) already carry the name the system gives them in its own language.
 */
function renamable(s: SourceInfo): boolean {
  if (s.origin.type === "gone") return false;
  return !(s.origin.type === "place" && (s.origin.kind === "home" || s.origin.kind === "userDir"));
}

/** Double click opens on the left, the middle button on the right (D24, D40); a second pane appears for it. */
function menuFor(s: SourceInfo, e: React.MouseEvent) {
  const items: MenuEntry[] = [
    // The menu comes from the mouse: it names the clicks, not Enter and Ctrl+Enter
    { label: t("Open on the left"), keys: t("Double click"), run: () => open(s, 0) },
    { label: t("Open on the right"), keys: t("Middle click"), run: () => open(s, 1) },
    SEPARATOR,
    ...(renamable(s) ? [{ label: t("Rename"), keys: "F2", run: () => uiStore.set((u) => ({ ...u, renameSource: s.id })) }] : []),
    {
      label: t("Hide"),
      checked: s.hidden,
      run: () =>
        void be.setSourceOverride(s.id, !s.hidden ? { hidden: true } : s.autoHidden ? { shown: true, hidden: false } : { hidden: false }),
    },
  ];
  if (s.group === "server" && s.origin.type !== "gone") {
    items.push({ label: t("Allow shell commands"), checked: s.shell, run: () => void be.setSourceOverride(s.id, { shell: !s.shell }) });
    items.push(SEPARATOR, { label: t("Check and repair …"), run: () => uiStore.set((u) => ({ ...u, connect: { repair: s.id } })) });
  }
  // Always offered: the clipboard may hold files from another program (M9), which only the paste reads
  items.push(SEPARATOR, { label: t("Paste here"), run: () => void dropFolderOf(s.id).then((dir) => paste({ source: s.id, locator: dir })) });
  uiStore.set((u) => ({ ...u, menu: { x: e.clientX, y: e.clientY, items } }));
}

/**
 * The second line of a source (D34): what is wrong, else where it is. Local sources and Proton Drive
 * have none: their name says it all, and a calm row is the normal state.
 */
function detailOf(s: SourceInfo, kind: DotKind): { text: string; tone: string } | null {
  if (kind === "needs") return { text: t("Sign-in needed"), tone: "text-warn" };
  if (kind === "error") return { text: t("Not reachable"), tone: "text-danger" };
  if (kind === "busy") return { text: t("Connecting …"), tone: "text-info" };
  const o = s.origin;
  if (o.type === "sshHost" || o.type === "ownServer") {
    const host = o.hostname ?? (o.type === "sshHost" ? o.alias : "");
    if (!host) return null;
    return { text: `${o.user ? `${o.user}@` : ""}${host}${o.port && o.port !== 22 ? `:${o.port}` : ""}`, tone: "text-ink-3" };
  }
  if (o.type === "rclone") return { text: rcloneKind(o.kind), tone: "text-ink-3" };
  return null;
}

/**
 * The name of a source, edited in its row. Enter or leaving the field keeps it, Escape does not; an
 * empty field gives the source its own name back (from the ssh-config, the folder, the remote).
 */
function RenameField({ s }: { s: SourceInfo }) {
  const [value, setValue] = useState(s.name);
  const done = useRef(false);
  const finish = (keep: boolean) => {
    if (done.current) return;
    done.current = true;
    const name = value.trim();
    if (keep && name !== s.name) void be.setSourceOverride(s.id, { name: name || null });
    uiStore.set((u) => ({ ...u, renameSource: null }));
    // Back to the row, so the keyboard stays in the source bar
    requestAnimationFrame(() => document.querySelector<HTMLElement>(`button[data-source="${CSS.escape(s.id)}"]`)?.focus());
  };
  return (
    <input
      autoFocus
      value={value}
      onFocus={(e) => e.currentTarget.select()}
      onChange={(e) => setValue(e.target.value)}
      onKeyDown={(e) => {
        if (e.key === "Enter") finish(true);
        if (e.key === "Escape") finish(false);
      }}
      onBlur={() => finish(true)}
      placeholder={t("Empty: the source's own name")}
      title={t("Empty: the source's own name")}
      aria-label={t("Name of the source")}
      spellCheck={false}
      className="-mx-1 block h-5 w-[calc(100%+0.5rem)] rounded-sx-s border border-accent bg-field px-1 text-sm leading-5 text-ink outline-none"
    />
  );
}

/**
 * One source. A drop on it goes into its last opened folder (D4); resting on it for 0.7 s opens a
 * small menu of its start and recent folders.
 */
/**
 * Which panes show this source (D41): both rows look the same, a number in a circle at the end says
 * which pane (1 left, 2 right); the active pane's number stands out.
 */
type Mark = { panes: Side[]; active: Side };

function PaneNumber({ side, active }: { side: Side; active: boolean }) {
  return (
    <span
      aria-hidden
      className={`flex size-4 shrink-0 items-center justify-center rounded-full text-[10px] leading-none font-semibold tabular-nums ${active ? "bg-accent-fill text-on-accent" : "border border-line-strong text-ink-3"}`}
    >
      {side + 1}
    </span>
  );
}

function SourceRow({ s, compact, mark }: { s: SourceInfo; compact: boolean; mark: Mark | null }) {
  const state = useStore(sourcesStore);
  const renaming = useStore(uiStore).renameSource === s.id;
  const kind = dotOf(s, state);
  const detail = detailOf(s, kind);
  const [over, setOver] = useState(false);
  const [menu, setMenu] = useState<string[] | null>(null);
  const timer = useRef<number | undefined>(undefined);
  const leave = () => {
    window.clearTimeout(timer.current);
    setOver(false);
  };
  // `what` is taken at the drop itself: the drag ends (and forgets it) before the folder is known
  // What a drop here does, armed by each dragover (the menu's folder, else the folder D4 picks)
  const dropInto = (dir?: string) => (what: NonNullable<typeof dragging>, move: boolean) => {
    void (dir ? Promise.resolve(dir) : dropFolderOf(s.id)).then((d) => transferTo(what, { source: s.id, locator: d }, move));
  };
  const dropped = (e: React.DragEvent) => {
    e.preventDefault();
    e.stopPropagation();
    runArmedDrop();
    setMenu(null);
    leave();
  };
  // The folder is looked up; a later dragover may have answered first (showDragLabel drops this one then)
  const label = async (e: React.DragEvent, dir?: string) => {
    const { clientX: x, clientY: y } = e;
    const move = dragMoves(e);
    const seq = dragSeq();
    const where = dir ?? (await dropFolderOf(s.id));
    showDragLabel(`${s.name}: ${shortPath(where, 32)}`, move, x, y, seq);
  };
  // While the name is edited the row is no button: a field inside a button gets its keys and clicks wrong
  if (renaming)
    return (
      <li className="relative">
        <div className="flex items-center gap-2 rounded-sx-m bg-hover px-3 py-1 text-sm">
          <Dot kind={kind} title={dotTitle(kind)} />
          <span className="min-w-0 flex-1">
            <RenameField s={s} />
            {detail && <span className={`block truncate text-[11px] leading-tight ${detail.tone}`}>{detail.text}</span>}
          </span>
        </div>
      </li>
    );
  return (
    <li className="relative">
      <button
        type="button"
        data-source={s.id}
        title={compact ? [s.name, dotTitle(kind)].filter(Boolean).join(" · ") : dotTitle(kind)}
        // One click only picks the source (D40): opening took a pane's place too easily by a slip
        onClick={(e) => e.currentTarget.focus()}
        onDoubleClick={() => open(s, 0)}
        onAuxClick={(e) => e.button === 1 && open(s, 1)}
        draggable={s.origin.type !== "gone"}
        onDragStart={(e) => {
          e.dataTransfer.setData(SOURCE_DRAG_TYPE, s.id);
          e.dataTransfer.effectAllowed = "link";
          sourceDragStore.set(s.id);
        }}
        onDragEnd={() => sourceDragStore.set(null)}
        onContextMenu={(e) => {
          e.preventDefault();
          menuFor(s, e);
        }}
        onKeyDown={(e) => {
          if (e.key === "Enter") {
            e.preventDefault();
            open(s, e.ctrlKey ? 1 : 0);
          } else if (e.key === "F2" && renamable(s) && !compact) {
            e.preventDefault();
            uiStore.set((u) => ({ ...u, renameSource: s.id }));
          }
        }}
        onDragOver={(e) => {
          if (!dragging || !carriesFiles(e.dataTransfer) || s.origin.type === "gone") return;
          e.preventDefault();
          e.dataTransfer.dropEffect = dragMoves(e) ? "move" : "copy";
          armDrop(dropInto(), dragMoves(e));
          void label(e);
          if (!over) {
            setOver(true);
            timer.current = window.setTimeout(async () => {
              const recent = sourcesStore.get().recent[s.id] ?? [];
              const root = await be.sourceRoot(s.id).catch(() => null);
              setMenu([...new Set([...(root ? [root] : []), ...recent])].slice(0, 6));
            }, 700);
          }
        }}
        onDragLeave={(e) => !e.currentTarget.parentElement?.contains(e.relatedTarget as Node) && leave()}
        onDrop={dropped}
        aria-current={mark?.panes.includes(mark.active) || undefined}
        className={`group relative flex w-full items-center gap-2 rounded-sx-m py-1 text-left text-sm outline-none focus:bg-hover ${compact ? "justify-center px-0" : "px-3"} ${over ? "bg-accent-soft ring-1 ring-accent" : mark ? "bg-accent-soft" : "hover:bg-hover"} ${s.hidden ? "opacity-60" : ""}`}
      >
        <Dot kind={kind} title={dotTitle(kind)} />
        {!compact && (
          <>
            <span className="min-w-0 flex-1">
              <span className={`block truncate ${mark ? "font-medium" : ""} ${s.origin.type === "gone" ? "text-ink-3 line-through" : ""}`}>{s.name}</span>
              {detail && <span className={`block truncate text-[11px] leading-tight ${detail.tone}`}>{detail.text}</span>}
            </span>
            {s.new && <span className="text-[11px] font-medium text-ok">{t("new")}</span>}
            {s.origin.type === "gone" && <span className="text-[11px] text-danger">{t("gone")}</span>}
            {mark && (
              <span className="flex shrink-0 gap-1" title={mark.panes.length > 1 ? t("Open in both panes") : mark.panes[0] === 0 ? t("Open in the left pane") : t("Open in the right pane")}>
                {mark.panes.map((p) => (
                  <PaneNumber key={p} side={p} active={p === mark.active} />
                ))}
              </span>
            )}
          </>
        )}
      </button>
      {menu && over && (
        <ul
          className="absolute top-0 left-full z-40 ml-1 min-w-[220px] rounded-sx-m border border-overlay-line bg-overlay py-1 fd-float"
          onDragLeave={(e) => !e.currentTarget.contains(e.relatedTarget as Node) && (setMenu(null), leave())}
        >
          {menu.map((dir) => (
            <li
              key={dir}
              className="px-3 py-1.5 text-sm text-ink hover:bg-overlay-hover"
              onDragOver={(e) => {
                e.preventDefault();
                e.stopPropagation();
                armDrop(dropInto(dir), dragMoves(e));
                void label(e, dir);
              }}
              onDrop={dropped}
            >
              {shortPath(dir, 36)}
            </li>
          ))}
        </ul>
      )}
    </li>
  );
}

/** The target whose name is being edited ("source|path"). */
const renamingTarget = store<string | null>(null);
const targetKey = (x: be.Target) => `${x.source}|${x.path}`;

function TargetNameField({ x }: { x: be.Target }) {
  const [value, setValue] = useState(targetName(x));
  const done = useRef(false);
  const finish = (keep: boolean) => {
    if (done.current) return;
    done.current = true;
    if (keep) renameTarget(x, value);
    renamingTarget.set(null);
    requestAnimationFrame(() => document.querySelector<HTMLElement>(`button[data-target="${CSS.escape(targetKey(x))}"]`)?.focus());
  };
  return (
    <input
      autoFocus
      value={value}
      onFocus={(e) => e.currentTarget.select()}
      onChange={(e) => setValue(e.target.value)}
      onKeyDown={(e) => {
        if (e.key === "Enter") finish(true);
        if (e.key === "Escape") finish(false);
        e.stopPropagation();
      }}
      onBlur={() => finish(true)}
      placeholder={t("Empty: the folder's name")}
      title={t("Empty: the folder's name")}
      aria-label={t("Name of the target")}
      spellCheck={false}
      className="-mx-1 block h-5 w-[calc(100%+0.5rem)] rounded-sx-s border border-accent bg-field px-1 text-sm leading-5 text-ink outline-none"
    />
  );
}

function targetMenu(x: be.Target, index: number, count: number, e: React.MouseEvent) {
  const usable = targetUsable(x);
  const items: MenuEntry[] = [
    { label: t("Open on the left"), keys: t("Double click"), disabled: !usable, run: () => void openSource(0, x.source, false, x.path) },
    { label: t("Open on the right"), keys: t("Middle click"), disabled: !usable, run: () => void openSource(1, x.source, false, x.path) },
    SEPARATOR,
    { label: t("Rename"), keys: "F2", run: () => renamingTarget.set(targetKey(x)) },
    { label: t("Hide"), checked: !!x.hidden, run: () => toggleHideTarget(x) },
    ...(count > 1
      ? [
          { label: t("Move up"), disabled: index === 0, run: () => moveTarget(x, -1) },
          { label: t("Move down"), disabled: index === count - 1, run: () => moveTarget(x, 1) },
        ]
      : []),
    SEPARATOR,
    { label: t("Paste here"), disabled: !usable, run: () => void paste({ source: x.source, locator: x.path }) },
    SEPARATOR,
    { label: t("Remove from targets"), danger: true, run: () => removeTarget(x) },
  ];
  uiStore.set((u) => ({ ...u, menu: { x: e.clientX, y: e.clientY, items } }));
}

/**
 * A target (D48): a drop sends to its folder, double click opens it there. Its source's dot shows
 * whether it can be reached; the second line says where it is.
 */
function TargetRow({ x, index, count, compact }: { x: be.Target; index: number; count: number; compact: boolean }) {
  const state = useStore(sourcesStore);
  const renaming = useStore(renamingTarget) === targetKey(x);
  const [over, setOver] = useState(false);
  const source = state.list.find((s) => s.id === x.source);
  const usable = targetUsable(x);
  const name = targetName(x);
  const place = `${source?.name ?? x.source}: ${x.path}`;
  const kind = source ? dotOf(source, state) : "error";
  const run = (what: NonNullable<typeof dragging>, move: boolean) => transferTo(what, { source: x.source, locator: x.path }, move);
  if (renaming && !compact)
    return (
      <li>
        <div className="flex items-center gap-2 rounded-sx-m bg-hover px-3 py-1 text-sm">
          <Flag size={13} className="shrink-0 text-accent-ink" aria-hidden />
          <span className="min-w-0 flex-1">
            <TargetNameField x={x} />
          </span>
        </div>
      </li>
    );
  return (
    <li>
      <button
        type="button"
        data-target={targetKey(x)}
        // One line only (the bar must not scroll): where it is, in the tooltip
        title={usable ? `${name} · ${place}` : `${name} · ${t("source missing")}`}
        onClick={(e) => e.currentTarget.focus()}
        onDoubleClick={() => usable && void openSource(0, x.source, false, x.path)}
        onAuxClick={(e) => e.button === 1 && usable && void openSource(1, x.source, false, x.path)}
        onContextMenu={(e) => {
          e.preventDefault();
          targetMenu(x, index, count, e);
        }}
        onKeyDown={(e) => {
          if (e.key === "Enter" && usable) {
            e.preventDefault();
            void openSource(e.ctrlKey ? 1 : 0, x.source, false, x.path);
          } else if (e.key === "F2" && !compact) {
            e.preventDefault();
            renamingTarget.set(targetKey(x));
          }
        }}
        onDragOver={(e) => {
          if (!dragging || !carriesFiles(e.dataTransfer) || !usable) return;
          e.preventDefault();
          e.dataTransfer.dropEffect = dragMoves(e) ? "move" : "copy";
          armDrop(run, dragMoves(e));
          showDragLabel(`${name}: ${shortPath(x.path, 32)}`, dragMoves(e), e.clientX, e.clientY, dragSeq());
          setOver(true);
        }}
        onDragLeave={(e) => !e.currentTarget.contains(e.relatedTarget as Node) && setOver(false)}
        onDrop={(e) => {
          e.preventDefault();
          e.stopPropagation();
          runArmedDrop();
          setOver(false);
        }}
        className={`group relative flex w-full items-center gap-2 rounded-sx-m py-1 text-left text-sm outline-none focus:bg-hover ${compact ? "justify-center px-0" : "px-3"} ${over ? "bg-accent-soft ring-1 ring-accent" : "hover:bg-hover"} ${x.hidden ? "opacity-60" : ""}`}
      >
        <Flag size={13} className={`shrink-0 ${usable ? "text-accent-ink" : "text-ink-3"}`} aria-hidden />
        {!compact && (
          <>
            <span className={`min-w-0 flex-1 truncate ${usable ? "" : "text-ink-3 line-through"}`}>{name}</span>
            {usable && <Dot kind={kind} title={dotTitle(kind)} />}
          </>
        )}
      </button>
    </li>
  );
}

/** The Source bar: every source with its status (docs/gestaltung.md). `compact`: only symbols (narrow window). */
export function SourceBar({ onSettings, compact }: { onSettings: () => void; compact: boolean }) {
  const state = useStore(sourcesStore);
  const marked = useStore(targetsStore);
  const shownTargets = marked.filter((x) => state.showHidden || !x.hidden);
  const hiddenCount = state.list.filter((s) => s.hidden).length + marked.filter((x) => x.hidden).length;
  const quick = (e: React.MouseEvent) => {
    const r = e.currentTarget.getBoundingClientRect();
    const items: MenuEntry[] = [
      {
        label: hiddenCount ? `${t("Show hidden")} (${hiddenCount})` : t("Show hidden"),
        checked: state.showHidden,
        run: () => setShowHidden(!state.showHidden),
      },
    ];
    uiStore.set((u) => ({ ...u, menu: { x: r.left, y: r.bottom + 4, items } }));
  };
  const quickButton = (
    <button type="button" onClick={quick} title={t("Quick settings")} aria-label={t("Quick settings")} className="rounded-sx-m p-1.5 text-ink-2 hover:bg-hover hover:text-ink">
      <SlidersHorizontal size={15} aria-hidden />
    </button>
  );
  const deck = useStore(deckStore);
  const markOf = (id: string): Mark | null => {
    const panes = ([0, 1] as Side[]).filter((p) => (p === 0 || deck.dual) && deck.panes[p].source === id);
    return panes.length ? { panes, active: deck.active } : null;
  };
  return (
    <nav
      aria-label={t("Sources")}
      data-area="sources"
      className="sx-chrome fd-side flex h-full min-w-0 flex-col text-ink"
      onKeyDownCapture={(e) => {
        if (((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "v") || (e.shiftKey && e.key === "Insert")) pasteKeyAt = Date.now();
      }}
      onPaste={(e) => {
        // Only a paste by key counts: on Linux the middle button pastes the primary selection, and the
        // middle click opens a source on the right (D24) — it must not start the assistant or paste files
        if (Date.now() - pasteKeyAt > 1000) return e.preventDefault();
        pasteKeyAt = 0;
        // Files copied in FileDeck (Ctrl+C) or in another program (M9: their paths come as text or
        // URIs) go into the focused source's last folder (D14, like D4)
        const on = (document.activeElement as HTMLElement | null)?.dataset.source;
        const text = e.clipboardData.getData("text/plain").trim();
        const files = Array.from(e.clipboardData.types).includes("text/uri-list") || text.startsWith("/") || text.startsWith("file://");
        if ((clipboard.get() || files) && on) {
          e.preventDefault();
          void dropFolderOf(on).then((dir) => paste({ source: on, locator: dir }));
          return;
        }
        // Text such as "user@host" pasted onto the source bar starts the assistant with it (M7)
        if (!text || text.includes("\n") || text.length > 300) return;
        e.preventDefault();
        uiStore.set((u) => ({ ...u, connect: { text } }));
      }}
      onKeyDown={(e) => {
        if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
        const all = [...e.currentTarget.querySelectorAll<HTMLButtonElement>("button[data-source], button[data-target]")];
        const i = all.indexOf(document.activeElement as HTMLButtonElement);
        all[Math.max(0, Math.min(all.length - 1, i + (e.key === "ArrowDown" ? 1 : -1)))]?.focus();
        e.preventDefault();
      }}
    >
      {/* The head, as in CodeDeck (D34): who is here, and the way to the settings */}
      <header className={`flex h-11 shrink-0 items-center gap-2 border-b border-line ${compact ? "justify-center" : "px-3"}`}>
        <img src="/filedeck.svg" alt="" width={22} height={22} className="shrink-0 rounded-[5px]" title={compact ? "FileDeck" : undefined} />
        {!compact && (
          <>
            <span className="min-w-0 flex-1 truncate text-sm font-semibold">FileDeck</span>
            {/* Quick settings beside the gear: what the bar shows, at hand (hidden sources and targets) */}
            {quickButton}
            <button type="button" onClick={onSettings} title={t("Settings")} aria-label={t("Settings")} className="rounded-sx-m p-1.5 text-ink-2 hover:bg-hover hover:text-ink">
              <Gear size={16} aria-hidden />
            </button>
          </>
        )}
      </header>
      <div className="flex-1 overflow-y-auto pb-2">
        {/* Targets first (D48): made by the user for the work of every day */}
        {shownTargets.length > 0 && (
          <section>
            {compact ? (
              <div className="flex justify-center pt-2.5 pb-0.5 text-ink-3" title={t("Targets")}>
                <Flag size={14} aria-hidden />
              </div>
            ) : (
              <h2 className="flex items-center gap-2 px-3 pt-3 pb-0.5 text-[11px] font-semibold tracking-wider text-ink-3 uppercase">
                <Flag size={13} strokeWidth={2} aria-hidden />
                {t("Targets")}
                <span className="rounded-full bg-hover px-1.5 text-[10px] leading-4 font-medium tracking-normal text-ink-3">{shownTargets.length}</span>
              </h2>
            )}
            <ul className="px-1">
              {shownTargets.map((x) => (
                <TargetRow key={targetKey(x)} x={x} index={marked.indexOf(x)} count={marked.length} compact={compact} />
              ))}
            </ul>
          </section>
        )}
        {GROUPS.map(({ group, icon: Icon, label }) => {
          const all = state.list.filter((s) => s.group === group);
          const shown = all.filter((s) => state.showHidden || !s.hidden);
          if (all.length === 0) return null;
          return (
            <section key={group}>
              {compact ? (
                <div className="flex justify-center pt-2.5 pb-0.5 text-ink-3" title={label()}>
                  <Icon size={14} aria-hidden />
                </div>
              ) : (
                <h2 className="flex items-center gap-2 px-3 pt-3 pb-0.5 text-[11px] font-semibold tracking-wider text-ink-3 uppercase">
                  <Icon size={13} strokeWidth={2} aria-hidden />
                  {label()}
                  <span className="rounded-full bg-hover px-1.5 text-[10px] leading-4 font-medium tracking-normal text-ink-3">{shown.length}</span>
                </h2>
              )}
              <ul className="px-1">
                {shown.map((s) => (
                  <SourceRow key={s.id} s={s} compact={compact} mark={markOf(s.id)} />
                ))}
              </ul>
            </section>
          );
        })}
        {state.list.length === 0 && !compact && <p className="px-3 pt-3 text-xs leading-relaxed text-ink-3">{t("Sources appear here once FileDeck has looked for them.")}</p>}
      </div>
      <div className={`flex items-center gap-1 border-t border-line p-2 ${compact ? "flex-col" : ""}`}>
        <button
          type="button"
          onClick={() => uiStore.set((u) => ({ ...u, connect: {} }))}
          title={t("Connect source")}
          className={`flex items-center gap-2 rounded-sx-m px-2 py-1.5 text-sm text-ink-2 hover:bg-hover hover:text-ink ${compact ? "" : "flex-1"}`}
        >
          <Plus size={15} aria-hidden />
          {!compact && t("Connect source")}
        </button>
        {compact && quickButton}
        {compact && (
          <button type="button" onClick={onSettings} title={t("Settings")} aria-label={t("Settings")} className="rounded-sx-m p-1.5 text-ink-2 hover:bg-hover hover:text-ink">
            <Gear size={16} aria-hidden />
          </button>
        )}
      </div>
    </nav>
  );
}
