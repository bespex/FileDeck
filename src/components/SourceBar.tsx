import { useRef, useState } from "react";
import { Cloud, Eye, EyeOff, HardDrive, Plus, Server, Settings as Gear } from "lucide-react";
import * as be from "../backend";
import type { SourceInfo } from "../backend";
import { t } from "../i18n";
import { clipboard, deckStore, openSource, paste, transferTo, type Side } from "../state/deck";
import { dotOf, dropFolderOf, setShowHidden, sourcesStore, type Dot as DotKind } from "../state/sources";
import { useStore } from "../state/store";
import { DRAG_TYPE, dragging, dragMoves, dragSeq, SEPARATOR, setDragging, showDragLabel, SOURCE_DRAG_TYPE, sourceDragStore, uiStore, type MenuEntry } from "../state/ui";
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
  if (clipboard.get()) {
    items.push(SEPARATOR, { label: t("Paste here"), run: () => void dropFolderOf(s.id).then((dir) => paste({ source: s.id, locator: dir })) });
  }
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
  const dropInto = (what: typeof dragging, dir: string, move: boolean) => {
    if (what) transferTo(what, { source: s.id, locator: dir }, move);
    setDragging(null);
    setMenu(null);
    leave();
    uiStore.set((u) => ({ ...u, dragLabel: null }));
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
        <div className="flex items-center gap-2 rounded-sx-m bg-hover px-3 py-1.5 text-sm">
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
          if (!e.dataTransfer.types.includes(DRAG_TYPE) || s.origin.type === "gone") return;
          e.preventDefault();
          e.dataTransfer.dropEffect = dragMoves(e) ? "move" : "copy";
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
        onDrop={(e) => {
          e.preventDefault();
          const what = dragging;
          const move = dragMoves(e);
          void dropFolderOf(s.id).then((dir) => dropInto(what, dir, move));
        }}
        aria-current={mark?.panes.includes(mark.active) || undefined}
        className={`group relative flex w-full items-center gap-2 rounded-sx-m py-1.5 text-left text-sm outline-none focus:bg-hover ${compact ? "justify-center px-0" : "px-3"} ${over ? "bg-accent-soft ring-1 ring-accent" : mark ? "bg-accent-soft" : "hover:bg-hover"} ${s.hidden ? "opacity-60" : ""}`}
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
                void label(e, dir);
              }}
              onDrop={(e) => {
                e.preventDefault();
                e.stopPropagation();
                dropInto(dragging, dir, dragMoves(e));
              }}
            >
              {shortPath(dir, 36)}
            </li>
          ))}
        </ul>
      )}
    </li>
  );
}

/** The Source bar: every source with its status (docs/gestaltung.md). `compact`: only symbols (narrow window). */
export function SourceBar({ onSettings, compact }: { onSettings: () => void; compact: boolean }) {
  const state = useStore(sourcesStore);
  const hiddenCount = state.list.filter((s) => s.hidden).length;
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
        // Files copied in FileDeck (Ctrl+C) go into the focused source's last folder (D14, like D4)
        const on = (document.activeElement as HTMLElement | null)?.dataset.source;
        if (clipboard.get() && on) {
          e.preventDefault();
          void dropFolderOf(on).then((dir) => paste({ source: on, locator: dir }));
          return;
        }
        // Text such as "user@host" pasted onto the source bar starts the assistant with it (M7)
        const text = e.clipboardData.getData("text/plain").trim();
        if (!text || text.includes("\n") || text.length > 300) return;
        e.preventDefault();
        uiStore.set((u) => ({ ...u, connect: { text } }));
      }}
      onKeyDown={(e) => {
        if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
        const all = [...e.currentTarget.querySelectorAll<HTMLButtonElement>("button[data-source]")];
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
            <button type="button" onClick={onSettings} title={t("Settings")} aria-label={t("Settings")} className="rounded-sx-m p-1.5 text-ink-2 hover:bg-hover hover:text-ink">
              <Gear size={16} aria-hidden />
            </button>
          </>
        )}
      </header>
      <div className="flex-1 overflow-y-auto pb-2">
        {GROUPS.map(({ group, icon: Icon, label }) => {
          const all = state.list.filter((s) => s.group === group);
          const shown = all.filter((s) => state.showHidden || !s.hidden);
          if (all.length === 0) return null;
          return (
            <section key={group}>
              {compact ? (
                <div className="flex justify-center pt-3 pb-1 text-ink-3" title={label()}>
                  <Icon size={14} aria-hidden />
                </div>
              ) : (
                <h2 className="flex items-center gap-2 px-3 pt-4 pb-1 text-[11px] font-semibold tracking-wider text-ink-3 uppercase">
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
        {hiddenCount > 0 && (
          <button
            type="button"
            onClick={() => setShowHidden(!state.showHidden)}
            title={state.showHidden ? t("Hide hidden sources") : t("Show hidden sources")}
            aria-label={state.showHidden ? t("Hide hidden sources") : t("Show hidden sources")}
            className="flex items-center gap-1 rounded-sx-m p-1.5 text-xs text-ink-3 hover:bg-hover hover:text-ink"
          >
            {state.showHidden ? <EyeOff size={15} aria-hidden /> : <Eye size={15} aria-hidden />}
            {!compact && hiddenCount}
          </button>
        )}
        <button
          type="button"
          onClick={() => uiStore.set((u) => ({ ...u, connect: {} }))}
          title={t("Connect source")}
          className={`flex items-center gap-2 rounded-sx-m px-2 py-1.5 text-sm text-ink-2 hover:bg-hover hover:text-ink ${compact ? "" : "flex-1"}`}
        >
          <Plus size={15} aria-hidden />
          {!compact && t("Connect source")}
        </button>
        {compact && (
          <button type="button" onClick={onSettings} title={t("Settings")} aria-label={t("Settings")} className="rounded-sx-m p-1.5 text-ink-2 hover:bg-hover hover:text-ink">
            <Gear size={16} aria-hidden />
          </button>
        )}
      </div>
    </nav>
  );
}
