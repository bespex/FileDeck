import { useEffect, useMemo, useRef, useState } from "react";
import { Flag } from "lucide-react";
import { dirStats, sourceRoot, type AskRequest, type CoreError, type DirStats } from "../backend";
import { formatDate, formatSize, shortPath } from "../format";
import { lang, plural, t, T } from "../i18n";
import { asksStore, reply } from "../state/asks";
import * as deck from "../state/deck";
import { sourceById, sourcesStore } from "../state/sources";
import { useStore } from "../state/store";
import { targetName, targetsStore, targetUsable } from "../state/targets";
import { uiStore } from "../state/ui";
import { hintText, sourceCaps } from "./Pane";
import * as be from "../backend";

/** The frame of every dialog: one coloured surface per screen, the decision (rule 2). */
function Frame({ title, children, onClose, wide }: { title: string; children: React.ReactNode; onClose: () => void; wide?: boolean }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    // The default action first (D14: Enter takes it), else the first field
    const first = ref.current?.querySelector<HTMLElement>("input") ?? ref.current?.querySelector<HTMLElement>("[data-autofocus]") ?? ref.current?.querySelector<HTMLElement>("button");
    first?.focus();
  }, []);
  return (
    <div role="dialog" aria-modal="true" aria-label={title} className="fixed inset-0 z-40 flex items-start justify-center bg-black/25 pt-[12vh]" onMouseDown={onClose}>
      <div
        ref={ref}
        className={`${wide ? "w-[520px]" : "w-[420px]"} max-w-[calc(100%-2rem)] rounded-sx-l border border-overlay-line bg-overlay p-4 fd-float`}
        onMouseDown={(e) => e.stopPropagation()}
        onKeyDown={(e) => {
          const el = e.target as HTMLElement;
          if (e.key === "Escape") {
            e.preventDefault();
            onClose();
          } else if (e.key === "Enter" && el.tagName !== "INPUT" && el.tagName !== "TEXTAREA" && !el.closest("[role=listbox]")) {
            // D14: Enter takes the focused button, else the default one
            e.preventDefault();
            (el.tagName === "BUTTON" ? el : ref.current?.querySelector<HTMLElement>("[data-autofocus]"))?.click();
          }
          e.stopPropagation();
        }}
      >
        <h2 className="mb-3 text-sm font-semibold text-ink">{title}</h2>
        {children}
      </div>
    </div>
  );
}

const button = "rounded-sx-m border border-line px-3 py-1.5 text-sm text-ink hover:bg-overlay-hover";
const primary = "rounded-sx-m bg-accent-fill px-3 py-1.5 text-sm text-on-accent hover:opacity-90";

/** A letter underlined as the key for the choice (D14: Ü, S, B). */
function Key({ text, letter }: { text: string; letter: string }) {
  const i = text.toLowerCase().indexOf(letter.toLowerCase());
  if (i < 0) return <>{text}</>;
  return (
    <>
      {text.slice(0, i)}
      <u>{text[i]}</u>
      {text.slice(i + 1)}
    </>
  );
}

function ConflictDialog({ ask }: { ask: AskRequest & { question: { kind: "conflict" } } }) {
  const q = ask.question;
  const [forAll, setForAll] = useState(false);
  // The target may be a source no pane has opened: ask for what it can do
  const [versions, setVersions] = useState(!!sourceCaps[q.targetSource]?.versions);
  useEffect(() => {
    void be.sourceCapabilities(q.targetSource).then((c) => setVersions(c.versions)).catch(() => {});
  }, [q.targetSource]);
  const choose = (resolution: "overwrite" | "skip" | "keepBoth") => reply(ask.id, { kind: "resolve", resolution, forAll });
  const labels = { overwrite: t("Overwrite"), skip: t("Skip"), keepBoth: t("Keep both") };
  // D14: Ü, S, B in German; O, S, K in English (both German words start with Ü)
  const keys = lang === "de" ? { overwrite: "ü", skip: "s", keepBoth: "b" } : { overwrite: "o", skip: "s", keepBoth: "k" };
  return (
    <Frame title={t("“{name}” already exists", { name: q.name })} onClose={() => reply(ask.id, { kind: "cancel" })} wide>
      <div
        onKeyDown={(e) => {
          const k = e.key.toLowerCase();
          if (k === keys.overwrite.toLowerCase()) choose("overwrite");
          else if (k === keys.skip.toLowerCase()) choose("skip");
          else if (k === keys.keepBoth.toLowerCase()) choose("keepBoth");
          else if (e.key === " " && (e.target as HTMLElement).tagName !== "INPUT") setForAll((v) => !v);
          else return;
          e.preventDefault();
        }}
      >
        <p className="text-sm text-ink-2">
          <T text="In {target}" target={<span className="text-ink">{`${sourceById(q.targetSource)?.name ?? q.targetSource}: ${shortPath(q.targetDir, 44)}`}</span>} />
        </p>
        <table className="mt-3 w-full text-sm">
          <tbody>
            <tr>
              <td className="py-1 pr-3 text-ink-3">{t("New")}</td>
              <td className="text-ink tabular-nums">{q.isDir ? t("Folder") : formatSize(q.newSize)}</td>
              <td className="text-right text-ink-2 tabular-nums">{formatDate(q.newModified)}</td>
            </tr>
            <tr>
              <td className="py-1 pr-3 text-ink-3">{t("There")}</td>
              <td className="text-ink tabular-nums">{q.isDir ? t("Folder") : formatSize(q.oldSize)}</td>
              <td className="text-right text-ink-2 tabular-nums">{formatDate(q.oldModified)}</td>
            </tr>
          </tbody>
        </table>
        {!q.isDir && versions && <p className="mt-2 text-xs text-ink-3">{t("Overwriting keeps the old file as an earlier version.")}</p>}
        {q.isDir && <p className="mt-2 text-xs text-ink-3">{t("Overwriting a folder merges into it: files of the same name are replaced.")}</p>}
        {q.more > 0 && (
          <label className="mt-3 flex items-center gap-2 text-sm text-ink-2">
            <input type="checkbox" checked={forAll} onChange={(e) => setForAll(e.target.checked)} />
            {t("Same for the next {n}", { n: q.more })}
          </label>
        )}
        <div className="mt-4 flex justify-end gap-2">
          <button type="button" className={button} onClick={() => choose("skip")}>
            <Key text={labels.skip} letter={keys.skip} />
          </button>
          <button type="button" className={button} onClick={() => choose("overwrite")}>
            <Key text={labels.overwrite} letter={keys.overwrite} />
          </button>
          <button type="button" data-autofocus className={primary} onClick={() => choose("keepBoth")}>
            <Key text={labels.keepBoth} letter={keys.keepBoth} />
          </button>
        </div>
      </div>
    </Frame>
  );
}

function SecretDialog({ ask }: { ask: AskRequest }) {
  const q = ask.question;
  const prompts =
    q.kind === "keyboardInteractive" ? q.prompts : [{ text: q.kind === "passphrase" ? t("Passphrase") : t("Password"), echo: false }];
  const [values, setValues] = useState<string[]>(prompts.map(() => ""));
  const send = () =>
    reply(ask.id, q.kind === "keyboardInteractive" ? { kind: "responses", values } : { kind: "secret", value: values[0] ?? "" });
  const title =
    q.kind === "passphrase"
      ? t("Passphrase for {key}", { key: shortPath(q.keyPath, 40) })
      : q.kind === "password" || q.kind === "keyboardInteractive"
        ? t("Sign in to {who}", { who: `${q.user}@${q.host}` })
        : "";
  const retry = "retry" in q && q.retry;
  return (
    <Frame title={title} onClose={() => reply(ask.id, { kind: "cancel" })}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          send();
        }}
      >
        {q.kind === "keyboardInteractive" && q.instructions && <p className="mb-2 text-sm text-ink-2">{q.instructions}</p>}
        {retry && <p className="mb-2 text-sm text-warn">{t("That was not right. Please try again.")}</p>}
        {prompts.map((p, i) => (
          <label key={i} className="mb-2 block text-sm text-ink-2">
            {p.text}
            <input
              type={p.echo ? "text" : "password"}
              autoComplete="off"
              value={values[i]}
              onChange={(e) => setValues((v) => v.map((x, j) => (j === i ? e.target.value : x)))}
              className="mt-1 w-full rounded-sx-m border border-line bg-field px-2 py-1.5 text-ink outline-none focus:border-accent"
            />
          </label>
        ))}
        <p className="mb-3 text-xs text-ink-3">
          {q.kind === "keyboardInteractive" ? t("Codes are not kept.") : t("FileDeck keeps it in memory until it ends, never on disk.")}
        </p>
        <div className="flex justify-end gap-2">
          <button type="button" className={button} onClick={() => reply(ask.id, { kind: "cancel" })}>
            {t("Cancel")}
          </button>
          <button type="submit" className={primary}>
            {t("Sign in")}
          </button>
        </div>
      </form>
    </Frame>
  );
}

function HostKeyDialog({ ask }: { ask: AskRequest & { question: { kind: "hostKey" } } }) {
  const q = ask.question;
  return (
    <Frame title={t("Trust {host}?", { host: q.port === 22 ? q.host : `${q.host}:${q.port}` })} onClose={() => reply(ask.id, { kind: "no" })} wide>
      <p className="text-sm text-ink-2">{t("FileDeck connects to this server for the first time. Compare the key with the one the server's admin gives you.")}</p>
      <p className="mt-3 text-xs text-ink-3">{q.algorithm}</p>
      <p className="font-mono text-sm break-all text-ink select-all">{q.fingerprint}</p>
      <p className="mt-3 text-xs text-ink-3">{t("Trusting writes the key into known_hosts, as ssh does.")}</p>
      <div className="mt-4 flex justify-end gap-2">
        <button type="button" className={button} onClick={() => reply(ask.id, { kind: "no" })}>
          {t("Cancel")}
        </button>
        <button type="button" data-autofocus className={primary} onClick={() => reply(ask.id, { kind: "yes" })}>
          {t("Trust and connect")}
        </button>
      </div>
    </Frame>
  );
}

/** The first open question of the core. */
export function AskDialog() {
  const asks = useStore(asksStore);
  const ask = asks[0];
  if (!ask) return null;
  switch (ask.question.kind) {
    case "conflict":
      return <ConflictDialog key={ask.id} ask={ask as AskRequest & { question: { kind: "conflict" } }} />;
    case "hostKey":
      return <HostKeyDialog key={ask.id} ask={ask as AskRequest & { question: { kind: "hostKey" } }} />;
    default:
      return <SecretDialog key={ask.id} ask={ask} />;
  }
}

/** Delete: into the trash, or for good where there is none (D8) or Shift+Del asked for it. */
export function DeleteDialog() {
  const { confirmDelete: c } = useStore(uiStore);
  const [error, setError] = useState<string | null>(null);
  if (!c) return null;
  const close = () => {
    setError(null);
    uiStore.set((u) => ({ ...u, confirmDelete: null }));
  };
  const what = c.items.length === 1 ? `„${c.items[0].name}“` : plural(c.items.length, "item");
  return (
    <Frame title={c.permanent ? t("Delete {what} for good?", { what }) : t("Move {what} to the trash?", { what })} onClose={close}>
      {c.permanent && <p className="text-sm text-warn">{t("This cannot be undone.")}</p>}
      {error && <p className="mt-2 text-sm text-danger">{error}</p>}
      <div className="mt-4 flex justify-end gap-2">
        <button type="button" className={button} onClick={close}>
          {t("Cancel")}
        </button>
        <button
          type="button"
          data-autofocus
          className={c.permanent ? "rounded-sx-m bg-danger px-3 py-1.5 text-sm text-on-accent" : primary}
          onClick={async () => {
            const err = await deck.remove(c.side, c.items, c.permanent);
            if (err) setError(hintText(err));
            else close();
          }}
        >
          {c.permanent ? t("Delete for good") : t("Move to trash")}
        </button>
      </div>
    </Frame>
  );
}

/**
 * A locked pane was asked to open another source (D27). The other pane is offered first, if it is free;
 * else unlock this one and open here.
 */
export function LockedPaneDialog() {
  const { lockedPane: c } = useStore(uiStore);
  const { panes } = useStore(deck.deckStore);
  if (!c) return null;
  const close = () => uiStore.set((u) => ({ ...u, lockedPane: null }));
  const here = panes[c.side];
  const there = deck.other(c.side);
  const free = !panes[there].locked || panes[there].source === c.source;
  const name = deck.sourceName(c.source);
  return (
    <Frame title={t("This pane is locked to {source}", { source: deck.sourceName(here.source) })} onClose={close} wide>
      <p className="text-sm text-ink-2">{t("Where should {source} open?", { source: name })}</p>
      <div className="mt-4 flex flex-wrap justify-end gap-2">
        <button type="button" className={button} onClick={close}>
          {t("Cancel")}
        </button>
        <button
          type="button"
          data-autofocus={free ? undefined : true}
          className={free ? button : primary}
          onClick={() => {
            close();
            deck.toggleLock(c.side);
            void deck.openSource(c.side, c.source, true, c.at);
          }}
        >
          {t("Unlock and open here")}
        </button>
        {free && (
          <button
            type="button"
            data-autofocus
            className={primary}
            onClick={() => {
              close();
              void deck.openSource(there, c.source, false, c.at);
            }}
          >
            {there === 1 ? t("Open on the right") : t("Open on the left")}
          </button>
        )}
      </div>
    </Frame>
  );
}

/**
 * Folder statistics in their own panel: counting can take a while on a big tree or a server, so the
 * numbers grow while it runs and "Stop" ends it; the panel can be closed at any time.
 */
export function StatsDialog() {
  const { stats: c } = useStore(uiStore);
  const [s, setS] = useState<DirStats | null>(null);
  const [error, setError] = useState<string | null>(null);
  const run = useRef<{ cancel: () => void } | null>(null);
  useEffect(() => {
    if (!c) return;
    setS(null);
    setError(null);
    const job = dirStats(c.source, c.dir, setS);
    run.current = job;
    job.done.then(setS).catch((e: CoreError) => e.kind !== "cancelled" && setError(hintText(e)));
    return () => job.cancel();
  }, [c]);
  if (!c) return null;
  const close = () => uiStore.set((u) => ({ ...u, stats: null }));
  const running = !s?.done && !error;
  const n = (v: number) => v.toLocaleString(lang);
  const rows: [string, string][] = s
    ? [
        [t("Directly in it"), t("{n} entries, {dirs} of them folders", { n: n(s.direct), dirs: n(s.directDirs) })],
        [t("Files in all"), n(s.files)],
        [t("Folders in all"), n(s.dirs)],
        [t("Depth"), s.depth === 0 ? t("empty") : s.depth === 1 ? t("1 (flat)") : n(s.depth)],
        [t("Space taken"), formatSize(s.bytes)],
        ...(s.largest ? [[t("Largest file"), `${formatSize(s.largest.size)} · ${shortPath(s.largest.locator.slice(c.dir.length + 1), 44)}`] as [string, string]] : []),
        [t("Links"), n(s.links)],
        ...(s.others ? [[t("Other entries"), n(s.others)] as [string, string]] : []),
      ]
    : [];
  return (
    <Frame title={t("Statistics: {folder}", { folder: shortPath(c.dir, 48) })} onClose={close} wide>
      {error ? (
        <p className="text-sm text-danger">{error}</p>
      ) : (
        <>
          <dl className="grid grid-cols-[auto_1fr] gap-x-6 gap-y-1.5 text-sm">
            {rows.map(([k, v]) => (
              <div key={k} className="contents">
                <dt className="text-ink-3">{k}</dt>
                <dd className="text-ink tabular-nums">{v}</dd>
              </div>
            ))}
          </dl>
          {s && s.linksOutCount > 0 && (
            <details className="mt-3 text-sm">
              <summary className="cursor-pointer text-ink-2">{s.linksOutCount === 1 ? t("1 link points out of the folder") : t("{n} links point out of the folder", { n: n(s.linksOutCount) })}</summary>
              <ul className="mt-1 max-h-40 overflow-auto font-mono text-xs text-ink-2">
                {s.linksOut.map((l) => (
                  <li key={l.link} className="truncate py-0.5" title={`${l.link} → ${l.target}`}>
                    {l.link.slice(c.dir.length + 1)} → {l.target}
                  </li>
                ))}
              </ul>
            </details>
          )}
          {s && s.unreadableCount > 0 && (
            <details className="mt-2 text-sm">
              <summary className="cursor-pointer text-warn">{s.unreadableCount === 1 ? t("1 folder could not be read") : t("{n} folders could not be read", { n: n(s.unreadableCount) })}</summary>
              <ul className="mt-1 max-h-32 overflow-auto font-mono text-xs text-ink-2">
                {s.unreadable.map((d) => (
                  <li key={d} className="truncate py-0.5" title={d}>
                    {d.slice(c.dir.length + 1)}
                  </li>
                ))}
              </ul>
            </details>
          )}
          {running && <p className="mt-3 text-xs text-ink-3">{t("Counting … {n} folders read so far", { n: n(s?.scanned ?? 0) })}</p>}
        </>
      )}
      <div className="mt-4 flex justify-end gap-2">
        {running && (
          <button type="button" className={button} onClick={() => run.current?.cancel()}>
            {t("Stop")}
          </button>
        )}
        <button type="button" data-autofocus className={running ? button : primary} onClick={close}>
          {t("Close")}
        </button>
      </div>
    </Frame>
  );
}

/** A message after something failed that has no place of its own. */
export function NoticeDialog() {
  const { notice } = useStore(uiStore);
  if (!notice) return null;
  const close = () => uiStore.set((u) => ({ ...u, notice: null }));
  return (
    <Frame title={t("That did not work")} onClose={close}>
      <p className="text-sm text-ink-2">{notice}</p>
      <div className="mt-4 flex justify-end">
        <button type="button" data-autofocus className={primary} onClick={close}>
          {t("OK")}
        </button>
      </div>
    </Frame>
  );
}

/** F5 / F6: the target in one line, Enter starts (D35). */
export function TransferConfirm() {
  const { confirmTransfer: c } = useStore(uiStore);
  if (!c) return null;
  const close = () => uiStore.set((u) => ({ ...u, confirmTransfer: null }));
  const n = deck.targets(c.side).length;
  return (
    <Frame title={t(c.move ? "Move to {target}" : "Copy to {target}", { target: c.label })} onClose={close}>
      <p className="text-sm text-ink-2">{plural(n, "item")}</p>
      <div className="mt-4 flex justify-end gap-2">
        <button type="button" className={button} onClick={close}>
          {t("Cancel")}
        </button>
        <button
          type="button"
          data-autofocus
          className={primary}
          onClick={() => {
            deck.toOtherPane(c.side, c.move);
            close();
          }}
        >
          {c.move ? t("Move") : t("Copy")}
        </button>
      </div>
    </Frame>
  );
}

/**
 * "Copy to … / Move to …": the targets first (D48, digits 1–9 pick them), then every source with its
 * start and recent folders (D14, like D4).
 */
export function TargetPicker() {
  const { picker: c } = useStore(uiStore);
  const sources = useStore(sourcesStore);
  const marked = useStore(targetsStore);
  const [index, setIndex] = useState(0);
  const options = useMemo(() => {
    const out: { source: string; name: string; dir: string | null; target?: true }[] = [];
    for (const x of marked.filter((x) => targetUsable(x) && !x.hidden)) out.push({ source: x.source, name: targetName(x), dir: x.path, target: true });
    for (const s of sources.list.filter((s) => !s.hidden && s.origin.type !== "gone")) {
      const recent = sources.recent[s.id] ?? [];
      if (recent.length === 0) out.push({ source: s.id, name: s.name, dir: null });
      for (const dir of recent) out.push({ source: s.id, name: s.name, dir });
    }
    return out;
  }, [sources, marked]);
  const numbered = options.filter((o) => o.target).length;
  if (!c) return null;
  const close = () => uiStore.set((u) => ({ ...u, picker: null }));
  const go = async (o: (typeof options)[number]) => {
    const p = deck.pane(c.side);
    if (!p.source) return close();
    const dir: string = o.dir ?? (await sourceRoot(o.source));
    deck.transferTo({ source: p.source, locators: deck.targets(c.side).map((e) => e.locator) }, { source: o.source, locator: dir }, c.move);
    close();
  };
  return (
    <Frame title={c.move ? t("Move to …") : t("Copy to …")} onClose={close} wide>
      <ul
        role="listbox"
        tabIndex={0}
        data-autofocus
        className="max-h-[50vh] overflow-y-auto outline-none"
        onKeyDown={(e) => {
          if (e.key === "ArrowDown") setIndex((i) => Math.min(options.length - 1, i + 1));
          else if (e.key === "ArrowUp") setIndex((i) => Math.max(0, i - 1));
          else if (e.key === "Enter" && options[index]) void go(options[index]);
          else if (/^[1-9]$/.test(e.key) && Number(e.key) <= numbered) void go(options[Number(e.key) - 1]);
          else return;
          e.preventDefault();
        }}
      >
        {options.map((o, i) => (
          <li
            key={`${o.source}|${o.dir}`}
            role="option"
            aria-selected={i === index}
            onClick={() => void go(o)}
            className={`flex cursor-default items-center gap-2 rounded-sx-s px-2 py-1.5 text-sm ${i === index ? "bg-accent-soft text-ink" : "text-ink-2 hover:bg-overlay-hover"} ${o.target && !options[i + 1]?.target ? "mb-1" : ""}`}
          >
            {numbered > 0 &&
              (o.target ? (
                <span className="flex w-8 shrink-0 items-center gap-1 text-accent-ink">
                  <Flag size={12} aria-hidden />
                  {i < 9 && <kbd className="font-sans text-[11px] text-ink-3">{i + 1}</kbd>}
                </span>
              ) : (
                <span className="w-8 shrink-0" />
              ))}
            <span className="shrink-0 font-medium">{o.name}</span>
            <span className="truncate text-ink-3">{o.target ? `${sourceById(o.source)?.name ?? o.source}: ${shortPath(o.dir!, 40)}` : o.dir ? shortPath(o.dir, 46) : t("start folder")}</span>
          </li>
        ))}
      </ul>
    </Frame>
  );
}

/** "View with … / Edit with …": the program for this kind of file, remembered, then it opens (D35, as in CodeDeck). */
export function AppPicker() {
  const { openWith: c } = useStore(uiStore);
  const [apps, setApps] = useState<be.FileApps | null>(null);
  const [query, setQuery] = useState("");
  const [index, setIndex] = useState(0);
  const side = c?.side;
  const entry = c?.entry;
  useEffect(() => {
    setApps(null);
    setQuery("");
    setIndex(0);
    if (!c) return;
    const local = !!sourceCaps[deck.pane(c.side).source ?? ""]?.localPaths;
    void be.fileApps(c.entry.name, local ? c.entry.locator : null).then(setApps);
  }, [side, entry]); // eslint-disable-line react-hooks/exhaustive-deps
  const rows = useMemo(() => {
    if (!apps || !c) return [];
    const current = apps[c.role];
    const q = query.trim().toLowerCase();
    // The type may bring every program that takes text/plain: the recommended ones come first
    const rank = (a: be.App) => (current.chosen && current.app?.id === a.id ? 0 : a.used ? 1 : a.recommended ? 2 : 3);
    const others = apps.candidates.filter((a) => a.id !== apps.system?.id && (!q || a.name.toLowerCase().includes(q)));
    const sorted = others.map((a, i) => ({ a, i })).sort((x, y) => rank(x.a) - rank(y.a) || x.i - y.i).map(({ a }) => a);
    const shown = q || apps.candidates.length <= 7 ? sorted : sorted.filter((a) => rank(a) < 3).slice(0, 6);
    return [
      { id: null as string | null, name: t("System default"), hint: apps.system?.name ?? t("none set"), on: !current.chosen },
      ...shown.map((a) => ({ id: a.id as string | null, name: a.name, hint: "", on: current.chosen && current.app?.id === a.id })),
    ];
  }, [apps, query, c]);
  if (!c) return null;
  const close = () => uiStore.set((u) => ({ ...u, openWith: null }));
  const pick = async (id: string | null) => {
    try {
      await be.chooseFileApp(c.entry.name, c.role, id);
    } finally {
      close();
    }
    void deck.activate(c.side, c.entry, c.role);
  };
  const title = c.role === "view" ? t("View {kind} with", { kind: apps?.kind ?? c.entry.name }) : t("Edit {kind} with", { kind: apps?.kind ?? c.entry.name });
  return (
    <Frame title={title} onClose={close} wide>
      <input
        data-autofocus
        value={query}
        onChange={(e) => {
          setQuery(e.target.value);
          setIndex(0);
        }}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown") setIndex((i) => Math.min(rows.length - 1, i + 1));
          else if (e.key === "ArrowUp") setIndex((i) => Math.max(0, i - 1));
          else if (e.key === "Enter" && rows[index]) void pick(rows[index].id);
          else return;
          e.preventDefault();
        }}
        placeholder={apps ? t("Search all {n} programs", { n: apps.candidates.length }) : "…"}
        className="mb-2 w-full rounded-sx-s border border-line bg-field px-2 py-1.5 text-sm text-ink outline-none focus:border-accent"
      />
      <p className="mb-1 px-2 text-xs text-ink-3">{t("Remembered for this kind of file.")}</p>
      <ul role="listbox" className="max-h-[50vh] overflow-y-auto">
        {rows.map((r, i) => (
          <li
            key={r.id ?? "system"}
            role="option"
            aria-selected={i === index}
            onClick={() => void pick(r.id)}
            className={`flex cursor-default gap-2 rounded-sx-s px-2 py-1.5 text-sm ${i === index ? "bg-accent-soft text-ink" : "text-ink-2 hover:bg-overlay-hover"}`}
          >
            <span className="w-4 shrink-0">{r.on ? "✓" : ""}</span>
            <span className="shrink-0 font-medium">{r.name}</span>
            <span className="truncate text-ink-3">{r.hint}</span>
          </li>
        ))}
      </ul>
    </Frame>
  );
}

/** The label beside the pointer while dragging: copy or move, and where. */
export function DragLabel() {
  const { dragLabel: d } = useStore(uiStore);
  // The label says only what dragMoves (state/ui.ts) said at the last dragover: the drop asks the same.
  // GTK sends a new dragover when Shift is pressed or let go, also while the pointer holds still.
  if (!d) return null;
  return (
    <div style={{ left: d.x + 14, top: d.y + 14 }} className="pointer-events-none fixed z-50 rounded-sx-m bg-overlay px-2 py-1 text-xs whitespace-nowrap text-ink fd-float">
      {t(d.move ? "Move to {target}" : "Copy to {target}", { target: d.target })}
    </div>
  );
}
