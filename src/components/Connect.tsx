import { Check, ChevronDown, ChevronRight, Copy, KeyRound, LoaderCircle, Minus, SquareTerminal, X } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import * as be from "../backend";
import type { CoreError, DiagnoseTarget, KeySetupPlan, ParsedInput, Step, StepReport } from "../backend";
import { t } from "../i18n";
import * as deck from "../state/deck";
import { deckStore } from "../state/deck";
import { sourceById, sourcesStore } from "../state/sources";
import { useStore } from "../state/store";
import { copyText, uiStore } from "../state/ui";
import { hintText } from "./Pane";

/*
 * The assistant "Connect source" (M7, docs/einrichtung.md section 3): a floating panel that leads from
 * one input field through the diagnosis chain to a saved source. The same panel checks and repairs a
 * source that fails (section 3.5). Setting up a key runs in a terminal (D37); the panel says before
 * what will happen there and follows it step by step.
 */

const STEP_LABEL: Record<Step, () => string> = {
  resolve: () => t("Find the server's address"),
  connect: () => t("Reach the server"),
  banner: () => t("SSH answers"),
  hostKey: () => t("Check the server's identity"),
  login: () => t("Log in"),
  sftp: () => t("Start SFTP"),
  listing: () => t("Read the start folder"),
  write: () => t("Test writing"),
  shell: () => t("Test shell commands"),
};

type Run = { state: "idle" } | { state: "running" } | { state: "done"; ok: boolean };

const field = "w-full rounded-sx-m border border-line bg-field px-2 py-1.5 text-sm text-ink outline-none focus:border-accent";
const button = "rounded-sx-m border border-line px-3 py-1.5 text-sm text-ink hover:bg-overlay-hover disabled:opacity-50";
const primary = "rounded-sx-m bg-accent-fill px-3 py-1.5 text-sm text-on-accent hover:opacity-90 disabled:opacity-50";
const heading = "mb-2 text-[11px] font-semibold tracking-wider text-ink-3 uppercase";

/** A name for a new source: the alias, else the host's first part ("u123" for a Storage Box). */
function suggestName(p: ParsedInput | null): string {
  if (!p) return "";
  if (p.alias) return p.alias;
  if (p.host.endsWith(".your-storagebox.de")) return `storagebox-${p.host.split(".")[0]}`;
  return p.host.split(".")[0] ?? p.host;
}

/** The sentences the terminal shows (D37), in the app's language. */
function keySetupTexts(plan: KeySetupPlan): be.KeySetupTexts {
  return {
    title: t("FileDeck: set up a key"),
    stepKey: t("Step 1: make a key"),
    keyExists: t("The key {path} exists already; it is used.", { path: plan.keyPath }),
    keyExplain: t(
      "ssh-keygen now asks for a passphrase, twice. It protects the key if someone gets the file. Leaving it empty (press Enter twice) is more convenient but less safe. What you type stays invisible.",
    ),
    stepCopy: t("Step 2: bring the key to the server"),
    copyExplain: t(
      "The server now asks for your password, once. What you type stays invisible; press Enter at the end. If ssh asks whether to continue connecting, type yes.",
    ),
    stepAgent: t("Step 3: add the key to the ssh-agent"),
    agentExplain: t("If the key has a passphrase, type it once more. Then FileDeck connects without asking."),
    done: t("Done. Go back to FileDeck: it checks the connection again by itself."),
    failedKey: t("The key could not be made. Read the message above, then try again in FileDeck."),
    failedCopy: t(
      "The key did not reach the server. Most often the password was wrong, or the server allows no log-in by password. Try again in FileDeck, or ask whoever runs the server.",
    ),
    pressEnter: t("Press Enter to close this window."),
  };
}

function StepIcon({ r }: { r: StepReport | undefined }) {
  if (!r) return <span className="block size-4 rounded-full border border-line" aria-hidden />;
  if (r.state === "running") return <LoaderCircle size={16} className="animate-spin text-info" aria-hidden />;
  if (r.state === "ok") return <Check size={16} className="text-ok" aria-hidden />;
  if (r.state === "failed") return <X size={16} className="text-danger" aria-hidden />;
  return <Minus size={16} className="text-ink-3" aria-hidden />;
}

/** A section that comes into view when it appears: the next step should never hide below the fold. */
function Appearing({ title, children }: { title: string; children: React.ReactNode }) {
  const ref = useRef<HTMLElement>(null);
  useEffect(() => {
    ref.current?.scrollIntoView({ behavior: "smooth", block: "nearest" });
  }, []);
  return (
    <section ref={ref}>
      <h3 className={heading}>{title}</h3>
      {children}
    </section>
  );
}

/** A button that shows or hides a part below it; the chevron says which (both helpers look the same). */
function Toggle({ open, label, onClick }: { open: boolean; label: string; onClick: () => void }) {
  const Icon = open ? ChevronDown : ChevronRight;
  return (
    <button
      type="button"
      aria-expanded={open}
      onClick={onClick}
      className={`flex items-center gap-1 rounded-sx-m border px-2 py-1 text-xs ${open ? "border-accent bg-accent-soft text-ink" : "border-line text-ink-2 hover:bg-overlay-hover hover:text-ink"}`}
    >
      <Icon size={13} aria-hidden />
      {label}
    </button>
  );
}

/** A command to copy, with its button. */
function Command({ text }: { text: string }) {
  return (
    <div className="flex items-start gap-2 rounded-sx-m bg-field px-2 py-1.5">
      <code className="min-w-0 flex-1 font-mono text-xs break-all text-ink-2 select-text">{text}</code>
      <button type="button" onClick={() => void copyText(text)} title={t("Copy")} aria-label={t("Copy")} className="shrink-0 rounded-sx-s p-0.5 text-ink-3 hover:text-ink">
        <Copy size={13} aria-hidden />
      </button>
    </div>
  );
}

/** The chain as it runs, with what to do where a step failed. */
function Chain({
  steps,
  order,
  onKeySetup,
  host,
}: {
  steps: Partial<Record<Step, StepReport>>;
  order: Step[];
  onKeySetup: (() => void) | null;
  host: string;
}) {
  return (
    <ol className="space-y-1.5">
      {order.map((step) => {
        const r = steps[step];
        const error: CoreError | null = r?.state === "failed" ? r.error : null;
        const detail = r && (r.state === "ok" || r.state === "skipped") ? r.detail : null;
        return (
          <li key={step} className="text-sm">
            <div className="flex items-center gap-2">
              <StepIcon r={r} />
              <span className={r ? "text-ink" : "text-ink-3"}>{STEP_LABEL[step]()}</span>
              {detail && <span className="min-w-0 flex-1 truncate text-right font-mono text-[11px] text-ink-3">{detail}</span>}
            </div>
            {error && (
              <div className="mt-1 ml-6 space-y-2">
                <p className="text-sm text-danger">{hintText(error)}</p>
                {error.kind === "hostKeyChanged" && (
                  <>
                    <p className="text-xs text-ink-3">
                      {t("If the server was really set up anew, remove the old key and check again. Otherwise someone may be in between: do not connect.")}
                    </p>
                    <Command text={`ssh-keygen -R ${host}`} />
                  </>
                )}
                {error.kind === "authRequired" && onKeySetup && (
                  <div className="flex flex-wrap items-center gap-2">
                    <button type="button" className={primary} onClick={onKeySetup}>
                      <KeyRound size={14} className="mr-1.5 inline" aria-hidden />
                      {t("Set up a key")}
                    </button>
                    <span className="text-xs text-ink-3">{t("A key logs you in without a password and is safer.")}</span>
                  </div>
                )}
                {error.message && error.message !== hintText(error) && (
                  <details className="text-xs text-ink-3">
                    <summary className="cursor-default">{t("Technical detail")}</summary>
                    <p className="mt-1 font-mono break-all select-text">{error.message}</p>
                  </details>
                )}
              </div>
            )}
          </li>
        );
      })}
    </ol>
  );
}

/** "Set up a key" (D37): what happens in the terminal, then where it is. */
function KeySetup({ target, name, onDone }: { target: DiagnoseTarget; name: string; onDone: (keyPath: string) => void }) {
  const [plan, setPlan] = useState<KeySetupPlan | null>(null);
  const [job, setJob] = useState<string | null>(null);
  const [state, setState] = useState<string>("");
  const [error, setError] = useState<string | null>(null);
  const [manual, setManual] = useState(false);
  const reported = useRef(false);
  useEffect(() => {
    be.keySetupPlan(target, name).then(setPlan, (e) => setError(hintText(e as CoreError)));
  }, [target, name]);
  // The run reports its step through a file; a look twice a second is plenty for a human to follow
  useEffect(() => {
    if (!job) return;
    const id = setInterval(() => void be.keySetupState(job).then(setState), 500);
    return () => clearInterval(id);
  }, [job]);
  useEffect(() => {
    if (state === "done" && plan && !reported.current) {
      reported.current = true;
      onDone(plan.keyPath);
    }
  }, [state, plan, onDone]);
  if (error) return <p className="text-sm text-danger">{error}</p>;
  if (!plan) return <p className="text-sm text-ink-3">…</p>;

  const start = () => {
    setError(null);
    setState("waiting");
    reported.current = false;
    be.keySetupStart(target, name, keySetupTexts(plan)).then(setJob, (e) => {
      setState("");
      setError(hintText(e as CoreError));
    });
  };
  const steps: { key: string; title: string; text: string }[] = [
    plan.keyExists
      ? { key: "keygen", title: t("Use your key"), text: t("The key {path} exists already; it is used.", { path: plan.keyPath }) }
      : {
          key: "keygen",
          title: t("Make a key"),
          text: t("The terminal asks for a passphrase. It protects the key; leaving it empty is more convenient."),
        },
    {
      key: "copy",
      title: t("Bring the key to the server"),
      text: plan.storageBox
        ? t("The Storage Box asks once for its password (from Hetzner's console). What you type stays invisible.")
        : t("The server asks once for your password. What you type stays invisible."),
    },
    { key: "agent", title: t("Add the key to the ssh-agent"), text: t("If an ssh-agent runs. With a passphrase you type it once more there.") },
  ];
  const order = ["waiting", "keygen", "copy", "agent", "done"];
  const failed = state.startsWith("failed:") ? state.slice("failed:".length) : null;
  const at = failed ?? state;
  const reached = (key: string) => order.indexOf(at) > order.indexOf(key) || state === "done";

  return (
    <div className="space-y-3 rounded-sx-m border border-line p-3">
      <p className="text-sm text-ink">
        {job ? t("Follow the steps in the terminal window.") : t("FileDeck opens a terminal and leads you through these steps:")}
      </p>
      <ol className="space-y-2">
        {steps.map((s, i) => {
          const now = job && at === s.key && !failed;
          const bad = failed === s.key;
          return (
            <li key={s.key} className="flex gap-2 text-sm">
              <span className="mt-0.5 shrink-0">
                {bad ? (
                  <X size={16} className="text-danger" aria-hidden />
                ) : job && reached(s.key) ? (
                  <Check size={16} className="text-ok" aria-hidden />
                ) : now ? (
                  <LoaderCircle size={16} className="animate-spin text-info" aria-hidden />
                ) : (
                  <span className="flex size-4 items-center justify-center rounded-full border border-line text-[10px] text-ink-3">{i + 1}</span>
                )}
              </span>
              <span>
                <span className={now ? "font-medium text-ink" : "text-ink"}>{s.title}</span>
                {now && <span className="ml-2 text-xs text-info">{t("now in the terminal")}</span>}
                <span className="block text-xs text-ink-3">{s.text}</span>
              </span>
            </li>
          );
        })}
      </ol>
      <p className="text-xs text-ink-3">{t("FileDeck sees neither the passphrase nor the password.")}</p>
      {state === "waiting" && <p className="text-sm text-info">{t("The terminal opens …")}</p>}
      {state === "done" && <p className="text-sm text-ok">{t("The key is set up. FileDeck checks the connection again.")}</p>}
      {failed === "keygen" && <p className="text-sm text-danger">{t("The key could not be made. The terminal says why.")}</p>}
      {failed === "copy" && (
        <p className="text-sm text-danger">
          {t("The key did not reach the server. Most often the password was wrong, or the server allows no log-in by password.")}
        </p>
      )}
      <div className="flex flex-wrap items-center gap-2">
        {(!job || failed) && (
          <button type="button" className={primary} onClick={start}>
            <SquareTerminal size={14} className="mr-1.5 inline" aria-hidden />
            {failed ? t("Try again") : t("Open the terminal")}
          </button>
        )}
        <button type="button" className="text-xs text-ink-3 hover:text-ink" onClick={() => setManual(!manual)}>
          {manual ? t("Hide the commands") : t("Rather type the commands yourself")}
        </button>
      </div>
      {manual && (
        <div className="space-y-1.5">
          {plan.commands.map((c) => (
            <Command key={c} text={c} />
          ))}
          <p className="text-xs text-ink-3">{t("Then check again here.")}</p>
        </div>
      )}
    </div>
  );
}

/** Where a new server is to be kept, and with what. */
function Save({ input, name, setName, start, onSaved }: { input: ParsedInput; name: string; setName: (n: string) => void; start: string | null; onSaved: (id: string) => void }) {
  const [where, setWhere] = useState<"filedeck" | "sshConfig">("filedeck");
  const [folder, setFolder] = useState("");
  const [shell, setShell] = useState(false);
  const [preview, setPreview] = useState<{ text: string; beforeLine: number | null } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const alias = name.trim().replace(/\s+/g, "-");
  const block = useMemo(
    () => ({
      alias,
      hostname: input.host,
      ...(input.user ? { user: input.user } : {}),
      ...(input.port && input.port !== 22 ? { port: input.port } : {}),
      ...(input.identityFile ? { identityFile: input.identityFile } : {}),
      ...(input.proxyJump ? { proxyJump: input.proxyJump } : {}),
    }),
    [alias, input],
  );
  useEffect(() => {
    if (where !== "sshConfig" || !alias) return setPreview(null);
    be.sshConfigPreview(block).then(setPreview, (e) => setError(hintText(e as CoreError)));
  }, [where, block, alias]);
  const taken = !!alias && sourcesStore.get().list.some((s) => s.id === `ssh:${alias}`);
  const save = async () => {
    setBusy(true);
    setError(null);
    try {
      let id: string;
      if (where === "sshConfig") {
        await be.sshConfigAppend(block);
        id = `ssh:${alias}`;
      } else {
        id = await be.addServer({
          name: name.trim(),
          hostname: input.host,
          port: input.port ?? 22,
          ...(input.user ? { user: input.user } : {}),
          ...(input.identityFile ? { identity_file: input.identityFile } : {}),
          ...(input.proxyJump ? { proxy_jump: input.proxyJump } : {}),
        });
      }
      if (shell || folder.trim()) await be.setSourceOverride(id, { ...(shell ? { shell: true } : {}), ...(folder.trim() ? { start: folder.trim() } : {}) });
      onSaved(id);
    } catch (e) {
      setError(hintText(e as CoreError));
      setBusy(false);
    }
  };
  return (
    <Appearing title={t("Keep it")}>
      <div className="space-y-3">
        <label className="block text-sm text-ink-2">
          {t("Name in the source bar")}
          <input value={name} onChange={(e) => setName(e.target.value)} className={`${field} mt-1`} spellCheck={false} />
        </label>
        <label className="block text-sm text-ink-2">
          {t("Start folder")}
          <input value={folder} onChange={(e) => setFolder(e.target.value)} placeholder={start ?? t("the home folder on the server")} className={`${field} mt-1 font-mono text-[13px]`} spellCheck={false} />
        </label>
        <label className="flex items-start gap-2 text-sm text-ink-2">
          <input type="checkbox" checked={shell} onChange={(e) => setShell(e.target.checked)} className="mt-1" />
          <span>
            {t("Allow shell commands")}
            <span className="block text-xs text-ink-3">
              {t("Faster copies on the server, folder sizes and checksums. Leave it off for Storage Boxes and servers with SFTP only.")}
            </span>
          </span>
        </label>
        <div className="space-y-1.5 text-sm text-ink-2" role="radiogroup" aria-label={t("Where to keep it")}>
          <label className="flex items-start gap-2">
            <input type="radio" checked={where === "filedeck"} onChange={() => setWhere("filedeck")} className="mt-1" />
            <span>
              {t("In FileDeck")}
              <span className="block text-xs text-ink-3">{t("Only FileDeck knows the server. Nothing in your files changes.")}</span>
            </span>
          </label>
          <label className="flex items-start gap-2">
            <input type="radio" checked={where === "sshConfig"} onChange={() => setWhere("sshConfig")} className="mt-1" />
            <span>
              {t("In ~/.ssh/config")}
              <span className="block text-xs text-ink-3">{t("Then “ssh {name}” works in a terminal too. FileDeck keeps a backup of the file.", { name: alias || "…" })}</span>
            </span>
          </label>
        </div>
        {where === "sshConfig" && preview && (
          <div>
            <p className="mb-1 text-xs text-ink-3">
              {preview.beforeLine ? t("This block goes before line {n}:", { n: String(preview.beforeLine) }) : t("This block goes at the end:")}
            </p>
            <pre className="rounded-sx-m bg-field px-2 py-1.5 font-mono text-xs text-ink-2 select-text">{preview.text}</pre>
          </div>
        )}
        {where === "sshConfig" && taken && <p className="text-sm text-danger">{t("A host of this name is in ~/.ssh/config already. Choose another name.")}</p>}
        {error && <p className="text-sm text-danger">{error}</p>}
        <div className="flex justify-end">
          <button type="button" className={primary} disabled={busy || !name.trim() || (where === "sshConfig" && taken)} onClick={() => void save()}>
            {t("Add to the source bar")}
          </button>
        </div>
      </div>
    </Appearing>
  );
}

const ORDER: Step[] = ["resolve", "connect", "banner", "hostKey", "login", "sftp", "listing"];

/** The panel. */
export function Connect() {
  const { connect: c } = useStore(uiStore);
  if (!c) return null;
  // A new key per request: a repair of another source or a fresh "Connect" starts empty
  return <Panel key={"repair" in c ? `repair:${c.repair}` : `new:${c.text ?? ""}`} request={c} />;
}

function Panel({ request }: { request: { text?: string } | { repair: string } }) {
  const repair = "repair" in request ? request.repair : null;
  const source = repair ? sourceById(repair) : undefined;
  const close = useCallback(() => uiStore.set((u) => ({ ...u, connect: null })), []);
  const [text, setText] = useState("text" in request ? (request.text ?? "") : "");
  const [parsed, setParsed] = useState<ParsedInput | null>(null);
  const [details, setDetails] = useState(false);
  const [edited, setEdited] = useState<ParsedInput | null>(null);
  const [writeTest, setWriteTest] = useState(false);
  const [steps, setSteps] = useState<Partial<Record<Step, StepReport>>>({});
  const [run, setRun] = useState<Run>({ state: "idle" });
  const [keySetup, setKeySetup] = useState(false);
  const [name, setName] = useState(source?.name ?? "");
  const [named, setNamed] = useState(false);
  const [boxUser, setBoxUser] = useState<string | null>(null);
  const [confirmRemove, setConfirmRemove] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const key = (e: KeyboardEvent) => e.key === "Escape" && close();
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [close]);

  // What the field says, as the core understands it (aliases of the ssh-config included)
  useEffect(() => {
    if (repair) return;
    const id = setTimeout(() => void be.parseConnectionInput(text).then(setParsed), 150);
    return () => clearTimeout(id);
  }, [text, repair]);
  const input = edited ?? parsed;
  useEffect(() => {
    if (!named) setName(suggestName(input));
  }, [input, named]);

  // An own server edited in the panel
  const own = source?.origin.type === "ownServer" ? source.origin : null;
  const [ownEdit, setOwnEdit] = useState<ParsedInput | null>(null);

  const target: DiagnoseTarget | null = repair
    ? { kind: "source", id: repair }
    : input
      ? { kind: "input", name: name.trim() || suggestName(input), input }
      : null;
  const keyName = name.trim() || suggestName(input) || "server";
  const targetKey = JSON.stringify(target);
  // A stable object for the key setup, so it does not plan anew on every keystroke elsewhere
  const stableTarget = useMemo(() => target, [targetKey]); // eslint-disable-line react-hooks/exhaustive-deps

  const check = useCallback(
    async (t0: DiagnoseTarget | null = target) => {
      if (!t0) return;
      setSteps({});
      setRun({ state: "running" });
      try {
        const ok = await be.diagnose(t0, { writeTest, checkShell: false }, (r) => setSteps((s) => ({ ...s, [r.step]: r })));
        setRun({ state: "done", ok });
        if (ok) setKeySetup(false);
      } catch (e) {
        setSteps({ resolve: { step: "resolve", state: "failed", error: e as CoreError } });
        setRun({ state: "done", ok: false });
      }
    },
    [targetKey, writeTest], // eslint-disable-line react-hooks/exhaustive-deps
  );

  // A repair starts checking at once
  useEffect(() => {
    if (repair) void check();
  }, [repair]); // eslint-disable-line react-hooks/exhaustive-deps

  const order = writeTest ? [...ORDER, "write" as Step] : ORDER;
  const start = steps.listing?.state === "ok" ? (steps.listing.detail?.split(" · ")[0] ?? null) : null;
  const known = !repair && input?.alias ? `ssh:${input.alias}` : null;
  const host = input?.host ?? (source?.origin.type === "sshHost" ? (source.origin.hostname ?? source.origin.alias) : own?.hostname) ?? "";

  const openIn = (id: string) => {
    void deck.openSource(deckStore.get().active, id);
    close();
  };
  const keyDone = (keyPath: string) => {
    // A new server keeps the key as its IdentityFile; a known host finds it in the agent
    if (!repair && input && !input.alias) {
      const next = { ...input, identityFile: keyPath };
      setEdited(next);
      void check({ kind: "input", name: keyName, input: next });
    } else void check();
  };

  const patch = (change: Partial<ParsedInput>) => setEdited({ ...(input ?? { alias: null, user: null, host: "", port: null, path: null, identityFile: null, proxyJump: null }), ...change });

  return (
    <div role="dialog" aria-modal="true" aria-label={t("Connect source")} className="absolute inset-0 z-20 flex items-start justify-center bg-black/20 pt-10" onMouseDown={close}>
      <section
        className="flex max-h-[88vh] w-[600px] max-w-[calc(100%-2rem)] flex-col overflow-hidden rounded-sx-l border border-overlay-line bg-overlay fd-float"
        onMouseDown={(e) => e.stopPropagation()}
      >
        <header className="flex items-center justify-between border-b border-overlay-line px-4 py-3">
          <h2 className="text-sm font-semibold text-ink">{source ? t("Check and repair “{name}”", { name: source.name }) : t("Connect a server")}</h2>
          <button type="button" onClick={close} aria-label={t("Close")} title={t("Close")} className="rounded-sx-m p-1 text-ink-2 hover:bg-overlay-hover hover:text-ink">
            <X size={16} aria-hidden />
          </button>
        </header>
        <div className="space-y-6 overflow-y-auto p-4">
          {!repair && (
            <section>
              <h3 className={heading}>{t("Which server?")}</h3>
              <input
                ref={inputRef}
                autoFocus
                value={text}
                onChange={(e) => {
                  setText(e.target.value);
                  setEdited(null);
                  setRun({ state: "idle" });
                  setSteps({});
                }}
                onKeyDown={(e) => e.key === "Enter" && input && !known && void check()}
                placeholder={t("user@host, user@host:port, sftp://… or a whole ssh command")}
                className={`${field} font-mono text-[13px]`}
                spellCheck={false}
              />
              <p className="mt-1.5 min-h-5 text-xs text-ink-3">
                {input
                  ? [
                      input.alias && t("host “{alias}” of your ssh-config", { alias: input.alias }),
                      input.user && t("user {user}", { user: input.user }),
                      !input.alias && t("host {host}", { host: input.host }),
                      input.port && t("port {port}", { port: String(input.port) }),
                      input.identityFile && t("key {path}", { path: input.identityFile }),
                      input.proxyJump && t("via {jump}", { jump: input.proxyJump }),
                    ]
                      .filter(Boolean)
                      .join(" · ")
                  : t("Paste what you have: FileDeck understands it.")}
              </p>
              <div className="mt-2 flex flex-wrap items-center gap-2">
                <span className="text-xs text-ink-3">{t("Or:")}</span>
                <Toggle
                  open={boxUser !== null}
                  label={t("Hetzner Storage Box")}
                  onClick={() => {
                    setBoxUser(boxUser === null ? "" : null);
                    setDetails(false);
                  }}
                />
                <Toggle
                  open={details}
                  label={t("Enter field by field")}
                  onClick={() => {
                    setDetails(!details);
                    setBoxUser(null);
                  }}
                />
              </div>
              {boxUser !== null && (
                <div className="mt-2 rounded-sx-m border border-line p-3">
                  <p className="mb-2 text-xs text-ink-3">
                    {t("The user name (u followed by digits) is in Hetzner's console under your Storage Box. FileDeck fills in the rest: host and port 23.")}
                  </p>
                  <input
                    value={boxUser}
                    autoFocus
                    onChange={(e) => {
                      const u = e.target.value.trim();
                      setBoxUser(u);
                      if (u) setText(`${u}@${u}.your-storagebox.de:23`);
                      setEdited(null);
                    }}
                    placeholder="u123456"
                    className={`${field} font-mono text-[13px]`}
                    spellCheck={false}
                  />
                </div>
              )}
              {details && (
                <div className="mt-2 grid grid-cols-[auto_1fr] items-center gap-x-3 gap-y-1.5 text-sm text-ink-2">
                  <span>{t("Host")}</span>
                  <input value={input?.host ?? ""} onChange={(e) => patch({ host: e.target.value, alias: null })} className={field} spellCheck={false} />
                  <span>{t("User")}</span>
                  <input value={input?.user ?? ""} onChange={(e) => patch({ user: e.target.value || null })} className={field} spellCheck={false} />
                  <span>{t("Port")}</span>
                  <input value={input?.port ?? ""} onChange={(e) => patch({ port: Number(e.target.value) || null })} placeholder="22" className={field} inputMode="numeric" />
                  <span>{t("Key file")}</span>
                  <input value={input?.identityFile ?? ""} onChange={(e) => patch({ identityFile: e.target.value || null })} placeholder="~/.ssh/id_ed25519" className={field} spellCheck={false} />
                  <span>{t("Jump host")}</span>
                  <input value={input?.proxyJump ?? ""} onChange={(e) => patch({ proxyJump: e.target.value || null })} placeholder={t("none")} className={field} spellCheck={false} />
                </div>
              )}
              {known && (
                <div className="mt-3 flex items-center gap-3 rounded-sx-m bg-accent-soft px-3 py-2 text-sm text-ink">
                  <span className="flex-1">{t("“{alias}” is in your ~/.ssh/config already and in the source bar.", { alias: input!.alias! })}</span>
                  <button type="button" className={primary} onClick={() => openIn(known)}>
                    {t("Open it")}
                  </button>
                </div>
              )}
            </section>
          )}

          {repair && own && (
            <section>
              <h3 className={heading}>{t("The server")}</h3>
              {ownEdit ? (
                <div className="grid grid-cols-[auto_1fr] items-center gap-x-3 gap-y-1.5 text-sm text-ink-2">
                  <span>{t("Host")}</span>
                  <input value={ownEdit.host} onChange={(e) => setOwnEdit({ ...ownEdit, host: e.target.value })} className={field} spellCheck={false} />
                  <span>{t("User")}</span>
                  <input value={ownEdit.user ?? ""} onChange={(e) => setOwnEdit({ ...ownEdit, user: e.target.value || null })} className={field} spellCheck={false} />
                  <span>{t("Port")}</span>
                  <input value={ownEdit.port ?? ""} onChange={(e) => setOwnEdit({ ...ownEdit, port: Number(e.target.value) || null })} className={field} inputMode="numeric" />
                  <span>{t("Key file")}</span>
                  <input value={ownEdit.identityFile ?? ""} onChange={(e) => setOwnEdit({ ...ownEdit, identityFile: e.target.value || null })} className={field} spellCheck={false} />
                  <span>{t("Jump host")}</span>
                  <input value={ownEdit.proxyJump ?? ""} onChange={(e) => setOwnEdit({ ...ownEdit, proxyJump: e.target.value || null })} placeholder={t("none")} className={field} spellCheck={false} />
                  <span />
                  <div className="flex justify-end gap-2">
                    <button type="button" className={button} onClick={() => setOwnEdit(null)}>
                      {t("Cancel")}
                    </button>
                    <button
                      type="button"
                      className={primary}
                      onClick={() =>
                        void be
                          .updateServer(repair, {
                            name: source!.name,
                            hostname: ownEdit.host,
                            port: ownEdit.port ?? 22,
                            ...(ownEdit.user ? { user: ownEdit.user } : {}),
                            ...(ownEdit.identityFile ? { identity_file: ownEdit.identityFile } : {}),
                            ...(ownEdit.proxyJump ? { proxy_jump: ownEdit.proxyJump } : {}),
                          })
                          .then(() => {
                            setOwnEdit(null);
                            void check();
                          })
                      }
                    >
                      {t("Save and check")}
                    </button>
                  </div>
                </div>
              ) : (
                <div className="flex items-center gap-3 text-sm">
                  <span className="min-w-0 flex-1 truncate font-mono text-[13px] text-ink-2">{`${own.user ? `${own.user}@` : ""}${own.hostname}${own.port !== 22 ? `:${own.port}` : ""}`}</span>
                  <button
                    type="button"
                    className={button}
                    onClick={() =>
                      setOwnEdit({ alias: null, host: own.hostname, user: own.user, port: own.port, path: null, identityFile: own.identityFile, proxyJump: own.proxyJump })
                    }
                  >
                    {t("Edit")}
                  </button>
                  {confirmRemove ? (
                    <button
                      type="button"
                      className="rounded-sx-m bg-danger px-3 py-1.5 text-sm text-on-accent"
                      onClick={() => void be.removeSource(repair).then(close)}
                    >
                      {t("Really remove")}
                    </button>
                  ) : (
                    <button type="button" className={button} onClick={() => setConfirmRemove(true)}>
                      {t("Remove")}
                    </button>
                  )}
                </div>
              )}
            </section>
          )}
          {repair && source?.origin.type === "sshHost" && (
            <p className="text-xs text-ink-3">
              {t("This host comes from {file}, line {line}. Change it there; FileDeck reads it again by itself.", {
                file: source.origin.file,
                line: String(source.origin.line),
              })}
            </p>
          )}

          {(repair || (input && !known)) && (
            <section>
              <h3 className={heading}>{t("Check the connection")}</h3>
              {run.state === "idle" ? (
                <div className="space-y-3">
                  <p className="text-sm text-ink-2">{t("FileDeck tries the connection step by step and says what is missing. It uses SSH and SFTP only.")}</p>
                  <label className="flex items-center gap-2 text-sm text-ink-2">
                    <input type="checkbox" checked={writeTest} onChange={(e) => setWriteTest(e.target.checked)} />
                    {t("Also test writing (makes and removes a probe folder)")}
                  </label>
                  <button type="button" className={primary} disabled={!target || !input?.host} onClick={() => void check()}>
                    {t("Check")}
                  </button>
                </div>
              ) : (
                <div className="space-y-3">
                  <Chain steps={steps} order={order} host={host} onKeySetup={keySetup ? null : () => setKeySetup(true)} />
                  {run.state === "done" && run.ok && <p className="text-sm text-ok">{t("The connection works.")}</p>}
                  {run.state === "done" && (
                    <div className="flex gap-2">
                      <button type="button" className={button} onClick={() => void check()}>
                        {t("Check again")}
                      </button>
                      {repair && run.ok && (
                        <button type="button" className={primary} onClick={() => openIn(repair)}>
                          {t("Open it")}
                        </button>
                      )}
                    </div>
                  )}
                </div>
              )}
            </section>
          )}

          {keySetup && stableTarget && (
            <Appearing title={t("Set up a key")}>
              <KeySetup target={stableTarget} name={keyName} onDone={keyDone} />
            </Appearing>
          )}

          {!repair && input && !known && run.state === "done" && run.ok && (
            <Save
              input={input}
              name={name}
              setName={(n) => {
                setName(n);
                setNamed(true);
              }}
              start={start}
              onSaved={openIn}
            />
          )}
        </div>
      </section>
    </div>
  );
}
