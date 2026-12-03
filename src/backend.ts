// The only place that talks to the Rust core (docs/architektur.md, section 7). Every function has a
// mock, so the interface runs in the browser preview without Tauri (`npx vite`): a small file system
// in memory with sources, transfers that move along and a conflict now and then.

import type { Appearance } from "@bespex/themes";

export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

type Values = Record<string, unknown>;

async function invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<T>(command, args);
}

// ---- Events: from the core in Tauri, from the mocks in the preview ----

const bus = new Map<string, Set<(payload: unknown) => void>>();

function mockEmit(event: string, payload: unknown) {
  bus.get(event)?.forEach((h) => h(payload));
}

async function listen<T>(event: string, handler: (payload: T) => void): Promise<() => void> {
  if (!inTauri) {
    const set = bus.get(event) ?? new Set();
    set.add(handler as (p: unknown) => void);
    bus.set(event, set);
    return () => void set.delete(handler as (p: unknown) => void);
  }
  const { listen } = await import("@tauri-apps/api/event");
  return listen<T>(event, (e) => handler(e.payload));
}

/**
 * Files from another program (M9): Tauri takes a drop that carries file paths (`text/uri-list`) and
 * reports it here instead of to the page; `leave` when such a drag leaves the window undropped. This
 * holds for FileDeck's own drags of local entries too, as they carry their paths for other programs.
 * In the preview nothing comes from outside; `window.fd.fileDrop(paths)` stands in for a drop.
 */
export type FileDrop = { type: "drop"; paths: string[] } | { type: "leave" };

export async function onFileDrop(handler: (e: FileDrop) => void): Promise<() => void> {
  if (!inTauri) return listen<FileDrop>("file_drop", handler);
  const { getCurrentWebview } = await import("@tauri-apps/api/webview");
  return getCurrentWebview().onDragDropEvent((e) => {
    if (e.payload.type === "drop") handler({ type: "drop", paths: e.payload.paths });
    else if (e.payload.type === "leave") handler({ type: "leave" });
  });
}

/**
 * The system clipboard for files (M9): `clipboardSet` offers local paths to other programs (Nemo) and
 * returns a stamp; `clipboardRead` says whether FileDeck's copy with that stamp is still the newest, or
 * which files another program copied or cut.
 */
export type Clip = { type: "own"; stamp: string } | { type: "files"; paths: string[]; cut: boolean } | { type: "none" };

let mockClip: Clip = { type: "none" };
let mockStamp = 0;

export function clipboardSet(paths: string[], cut: boolean): Promise<string> {
  if (inTauri) return invoke<string>("clipboard_set", { paths, cut });
  const stamp = `mock:${++mockStamp}`;
  mockClip = { type: "own", stamp };
  return Promise.resolve(stamp);
}

export function clipboardRead(): Promise<Clip> {
  if (inTauri) return invoke<Clip>("clipboard_read");
  return Promise.resolve(mockClip);
}

/** The preview's stand-in for Ctrl+C / Ctrl+X in another program: `window.fd.otherCopy(paths, cut)`. */
export const mockOtherCopy = (paths: string[], cut = false) => {
  mockClip = { type: "files", paths, cut };
};

/** The preview's stand-in for a drop from another program. */
export const mockFileDrop = (paths: string[]) => mockEmit("file_drop", { type: "drop", paths });

/** The preview keeps what the core would keep in localStorage. */
function mockStore(name: string) {
  const key = `filedeck.mock.${name}`;
  const read = (): Values => {
    try {
      return JSON.parse(localStorage.getItem(key) ?? "{}");
    } catch {
      return {};
    }
  };
  return {
    all: async () => read(),
    set: async (k: string, v: unknown) => {
      const values = read();
      if (v === null || v === undefined) delete values[k];
      else values[k] = v;
      localStorage.setItem(key, JSON.stringify(values));
    },
  };
}

const mockSettings = mockStore("settings");
const mockState = mockStore("state");

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

// ---- Settings and window state ----

/** Settings in ~/.config/filedeck/config.toml. */
export interface Settings {
  language?: "en" | "de";
  appearance?: Appearance;
  proton_cli?: string;
  /** The terminal program for "Terminal here"; unset: `$TERMINAL`, then the usual ones. */
  terminal?: string;
  /** The key bar under the Deck (D35); on unless false. */
  keybar?: boolean;
}

export const settings = (): Promise<Settings> => (inTauri ? invoke<Settings>("settings") : (mockSettings.all() as Promise<Settings>));

/** `null` removes the setting (back to the default). */
export const setSetting = (key: keyof Settings, value: unknown): Promise<void> =>
  inTauri ? invoke("set_setting", { key, value: value ?? null }) : mockSettings.set(key, value);

/** F12: the web inspector of a development build (D35: the window has no right-click menu). */
export const toggleDevtools = (): Promise<void> => (inTauri ? invoke<void>("toggle_devtools") : Promise.resolve());

/** The window's state in ~/.local/state/filedeck/ui.json: widths, what is folded, recent folders. */
export const uiState = (): Promise<Values> => (inTauri ? invoke<Values>("ui_state") : mockState.all());

export const setUiState = (key: string, value: unknown): Promise<void> =>
  inTauri ? invoke("set_ui_state", { key, value: value ?? null }) : mockState.set(key, value);

// ---- Types as the core sends them ----

/** A next step for the user: English key into the dictionary, with values (`t(hint.key, hint.params)`). */
export interface Hint {
  key: string;
  params: Record<string, string>;
}

export interface CoreError {
  kind: string;
  message: string;
  hint: Hint | null;
}

export type Group = "local" | "server" | "cloud";

export type Origin =
  | { type: "place"; kind: "home" | "userDir" | "bookmark" | "mount"; path: string }
  | { type: "sshHost"; alias: string; hostname: string | null; user: string | null; port: number | null; file: string; line: number }
  | { type: "ownServer"; hostname: string; user: string | null; port: number; identityFile: string | null; proxyJump: string | null }
  | { type: "gone" }
  | { type: "cloud"; cli: string }
  /** A remote of rclone (M6c): its name in rclone.conf and its type ("drive", "s3" …). */
  | { type: "rclone"; remote: string; kind: string };

export interface SourceInfo {
  id: string;
  name: string;
  group: Group;
  origin: Origin;
  hidden: boolean;
  autoHidden: boolean;
  new: boolean;
  start: string | null;
  shell: boolean;
}

/** Changes to a source, as kept in sources.toml; only the fields given change. */
export interface SourceOverride {
  /** `null` gives the source its own name back. */
  name?: string | null;
  hidden?: boolean;
  shown?: boolean;
  start?: string;
  shell?: boolean;
}

export interface OwnServer {
  name: string;
  hostname: string;
  port: number;
  user?: string;
  identity_file?: string;
  proxy_jump?: string;
}

export type Reach = { state: "reachable" } | { state: "unreachable"; reason: string } | { state: "skipped" };

export type SourceStatus =
  | { state: "notConnected" | "reachable" | "unreachable" | "connecting" | "ready" }
  | { state: "needsUser"; reason: "password" | "hostKey" | "login" }
  | { state: "failed"; error: CoreError };

export type EntryKind = { type: "file" } | { type: "dir" } | { type: "symlink"; target: "file" | "dir" | "other" | null } | { type: "other" };

export interface FileEntry {
  name: string;
  path: string;
  locator: string;
  kind: EntryKind;
  size: number | null;
  modified: string | null;
  source: string;
  flags: { hidden: boolean; nameUnreadable: boolean; notTransferable: boolean; readOnly: boolean; sizeEstimated: boolean; sameName: boolean };
}

export const isDirLike = (e: FileEntry) => e.kind.type === "dir" || (e.kind.type === "symlink" && e.kind.target === "dir");

export interface Capabilities {
  localPaths: boolean;
  serverCopy: boolean;
  serverMove: boolean;
  trash: boolean;
  dirSize: boolean;
  checksum: boolean;
  terminal: boolean;
  /** Overwriting a file keeps the old one as an earlier version. */
  versions: boolean;
}

export type JobKind = "copy" | "move";
export type Route = "server" | "direct" | "bridge";
export type Resolution = "overwrite" | "skip" | "keepBoth";

export interface Endpoint {
  source: string;
  locator: string;
}

export interface JobRequest {
  kind: JobKind;
  items: Endpoint[];
  target: Endpoint;
  onConflict?: Resolution | null;
}

export interface JobInfo {
  id: number;
  kind: JobKind;
  items: string[];
  sources: string[];
  target: Endpoint;
  state: { state: "waiting" | "running" | "done" | "cancelled" } | { state: "failed"; error: CoreError };
  routes: Route[];
  bytesDone: number;
  bytesTotal: number;
  filesDone: number;
  filesTotal: number;
  current: string | null;
  skipped: { name: string; error: CoreError }[];
  failed: { name: string; error: CoreError }[];
}

export interface OpenedFile {
  key: string;
  source: string;
  locator: string;
  name: string;
  local: string;
  changed: boolean;
}

export interface PromptText {
  text: string;
  echo: boolean;
}

export type Question =
  | { kind: "hostKey"; source: string; host: string; port: number; algorithm: string; fingerprint: string }
  | { kind: "password"; source: string; user: string; host: string; retry: boolean }
  | { kind: "passphrase"; source: string; keyPath: string; retry: boolean }
  | { kind: "keyboardInteractive"; source: string; user: string; host: string; name: string; instructions: string; prompts: PromptText[]; retry: boolean }
  | {
      kind: "conflict";
      job: number;
      name: string;
      targetSource: string;
      targetDir: string;
      isDir: boolean;
      newSize: number | null;
      newModified: string | null;
      oldSize: number | null;
      oldModified: string | null;
      more: number;
    };

export interface AskRequest {
  id: number;
  question: Question;
}

export type AnswerOut =
  | { kind: "yes" }
  | { kind: "no" }
  | { kind: "secret"; value: string }
  | { kind: "responses"; values: string[] }
  | { kind: "resolve"; resolution: Resolution; forAll: boolean }
  | { kind: "cancel" };

export interface KeyReport {
  agent: "running" | "off" | "missing";
  agentKeys: number;
  files: { path: string; encrypted: boolean; inAgent: boolean; tooOpen: boolean }[];
  login: "agentKey" | "keyFile" | "lockedKey" | "noKey";
  hostKnown: boolean;
  hints: Hint[];
}

export interface ParsedInput {
  alias: string | null;
  user: string | null;
  host: string;
  port: number | null;
  path: string | null;
  identityFile: string | null;
  proxyJump: string | null;
}

export type Step = "resolve" | "connect" | "banner" | "hostKey" | "login" | "sftp" | "listing" | "write" | "shell";

export type StepReport = { step: Step } & (
  | { state: "running" }
  | { state: "ok"; detail: string | null }
  | { state: "failed"; error: CoreError }
  | { state: "skipped"; detail: string | null }
);

export type DiagnoseTarget = { kind: "source"; id: string } | { kind: "input"; name: string; input: ParsedInput };

export interface HostBlock {
  alias: string;
  hostname: string;
  user?: string;
  port?: number;
  identityFile?: string;
  proxyJump?: string;
}

// ---- The preview's world: sources and a file system in memory ----

const HOME = "/home/kai";
/** The preview's files speak the preview's language: German names in German, English ones otherwise
 *  (the screenshots for the website are taken in English). */
const MOCK_EN: Record<string, string> = {
  Dokumente: "Documents", Bilder: "Pictures", "Viele Dateien": "Many files", "projekt.zip": "project.zip",
  "Angebot 2026.pdf": "Offer 2026.pdf", "Notizen.md": "Notes.md", Verträge: "Contracts", "Miete.pdf": "Rent.pdf",
  "Hafen.jpg": "Harbour.jpg", "Kai am Abend.jpg": "Quay at dusk.jpg", Urlaub: "Holiday", "Strand.jpg": "Beach.jpg",
  "rechnung.pdf": "invoice.pdf", "Meine Ablage": "My Drive", "Lebenslauf.pdf": "CV.pdf", Fotos: "Photos",
  "Leuchtturm.jpg": "Lighthouse.jpg", "Projektplan.gdoc": "Project plan.gdoc", "Steuer 2025": "Taxes 2025",
  "Belege.zip": "Receipts.zip", "Notizen.protondoc": "Notes.protondoc", "Rechnung.pdf": "Invoice.pdf",
  "fotos-november.tar": "photos-november.tar",
};
const mockEnglish = (() => {
  try {
    const saved = localStorage.getItem("filedeck.lang");
    return saved ? saved === "en" : !navigator.language.toLowerCase().startsWith("de");
  } catch {
    return false;
  }
})();
const N = (name: string) => (mockEnglish ? (MOCK_EN[name] ?? name) : name);
const DOCS = `${HOME}/${N("Dokumente")}`;
const now = new Date().toISOString();
const ago = (days: number) => new Date(Date.now() - days * 86400000).toISOString();

const MOCK_SOURCES: SourceInfo[] = [
  { id: "local:home", name: "Home", group: "local", origin: { type: "place", kind: "home", path: HOME }, hidden: false, autoHidden: false, new: false, start: null, shell: false },
  {
    id: `local:${DOCS}`,
    name: N("Dokumente"),
    group: "local",
    origin: { type: "place", kind: "userDir", path: DOCS },
    hidden: false,
    autoHidden: false,
    new: false,
    start: null,
    shell: false,
  },
  {
    id: "ssh:hetzner-box",
    name: "hetzner-box",
    group: "server",
    origin: { type: "sshHost", alias: "hetzner-box", hostname: "u123.your-storagebox.de", user: "u123", port: 23, file: "~/.ssh/config", line: 4 },
    hidden: false,
    autoHidden: false,
    new: true,
    start: null,
    shell: false,
  },
  {
    id: "ssh:build-01",
    name: "build-01",
    group: "server",
    origin: { type: "sshHost", alias: "build-01", hostname: "10.0.0.7", user: null, port: null, file: "~/.ssh/config", line: 9 },
    hidden: false,
    autoHidden: false,
    new: false,
    start: null,
    shell: true,
  },
  {
    id: "ssh:github.com",
    name: "github.com",
    group: "server",
    origin: { type: "sshHost", alias: "github.com", hostname: null, user: "git", port: null, file: "~/.ssh/config", line: 1 },
    hidden: true,
    autoHidden: true,
    new: false,
    start: null,
    shell: false,
  },
  { id: "proton:default", name: "Proton Drive", group: "cloud", origin: { type: "cloud", cli: "~/apps/proton-drive" }, hidden: false, autoHidden: false, new: false, start: null, shell: false },
  { id: "rclone:GDRIVE", name: "GDRIVE", group: "cloud", origin: { type: "rclone", remote: "GDRIVE", kind: "drive" }, hidden: false, autoHidden: false, new: true, start: null, shell: false },
];

const ROOTS: Record<string, string> = {
  "local:home": HOME,
  [`local:${DOCS}`]: DOCS,
  "ssh:hetzner-box": "/home",
  "ssh:build-01": "/root",
  "proton:default": "/my-files",
  "rclone:GDRIVE": "/",
};

/** Per source: path → entries of that folder. The big folder is made when first opened. */
const fs = new Map<string, Map<string, FileEntry[]>>();

function entry(source: string, dir: string, name: string, kind: "file" | "dir", size: number | null, modified: string): FileEntry {
  const path = `${dir === "/" ? "" : dir}/${name}`;
  return {
    name,
    path,
    locator: path,
    kind: { type: kind },
    size: kind === "file" ? size : null,
    modified,
    source,
    flags: { hidden: name.startsWith("."), nameUnreadable: false, notTransferable: name.endsWith(".protondoc") || name.endsWith(".gdoc"), readOnly: false, sizeEstimated: false, sameName: false },
  };
}

function tree(source: string, root: string, spec: Record<string, unknown>) {
  const map = fs.get(source) ?? new Map<string, FileEntry[]>();
  fs.set(source, map);
  const walk = (dir: string, node: Record<string, unknown>) => {
    const list: FileEntry[] = [];
    for (const [raw, value] of Object.entries(node)) {
      const name = N(raw);
      if (typeof value === "number") list.push(entry(source, dir, name, "file", value, ago(name.length % 40)));
      else {
        list.push(entry(source, dir, name, "dir", null, ago(name.length % 20)));
        walk(`${dir === "/" ? "" : dir}/${name}`, value as Record<string, unknown>);
      }
    }
    map.set(dir, list);
  };
  walk(root, spec);
}

if (!inTauri) {
  tree("local:home", HOME, {
    Dokumente: { "Angebot 2026.pdf": 182_331, "Notizen.md": 4_210, Verträge: { "Miete.pdf": 92_000 } },
    Bilder: { "Hafen.jpg": 3_412_998, "Kai am Abend.jpg": 2_104_552, Urlaub: { "Strand.jpg": 4_002_001 } },
    Downloads: { "filedeck-0.1.0.AppImage": 92_310_221, "rechnung.pdf": 51_877 },
    "Viele Dateien": {},
    ".bashrc": 3_771,
    "projekt.zip": 18_220_441,
  });
  tree(`local:${DOCS}`, DOCS, { "Angebot 2026.pdf": 182_331, "Notizen.md": 4_210, Verträge: { "Miete.pdf": 92_000 } });
  tree("ssh:hetzner-box", "/home", { inbox: {}, backups: { "2026": { "fotos-november.tar": 1_240_000_000 }, "2025": {} }, "readme.txt": 812 });
  tree("ssh:build-01", "/root", { releases: { "v0.1.0": { "filedeck.deb": 12_331_022 } }, "build.log": 88_102 });
  tree("rclone:GDRIVE", "/", { "Meine Ablage": { "Lebenslauf.pdf": 140_220 }, Fotos: { "Leuchtturm.jpg": 2_880_101 }, "Projektplan.gdoc": 0 });
  // Files another program offers (the preview's stand-in for Nemo: window.fd.fileDrop(["/media/stick/Foto vom Stick.jpg"]))
  tree("local:system", "/media/stick", { "Foto vom Stick.jpg": 2_400_118, Scans: { "Brief.pdf": 210_004 } });
  tree("proton:default", "/my-files", { Fotos: { "Hafen.jpg": 3_412_998 }, "Steuer 2025": { "Belege.zip": 8_000_123 }, "Notizen.protondoc": 1_200, "Rechnung.pdf": 51_877 });
}

function mockFolder(source: string, dir: string): FileEntry[] | undefined {
  const map = fs.get(source);
  if (!map) return undefined;
  if (source === "local:home" && dir === `${HOME}/${N("Viele Dateien")}` && (map.get(dir)?.length ?? 0) === 0) {
    const list: FileEntry[] = [];
    for (let i = 0; i < 50_000; i++) list.push(entry(source, dir, `datei-${String(i).padStart(5, "0")}.txt`, "file", (i * 7919) % 900_000, ago(i % 365)));
    map.set(dir, list);
  }
  return map.get(dir);
}

function mockError(kind: string, message: string, key?: string, params: Record<string, string> = {}): CoreError {
  return { kind, message, hint: key ? { key, params } : null };
}

/** A fresh copy of an entry under a new folder and name (for mock transfers). */
function moved(e: FileEntry, source: string, dir: string, name = e.name): FileEntry {
  const path = `${dir === "/" ? "" : dir}/${name}`;
  return { ...e, name, path, locator: path, source, modified: now };
}

function copyTree(from: string, at: string, to: string, dir: string, name: string) {
  const src = fs.get(from)?.get(at);
  const map = fs.get(to)!;
  const target = `${dir === "/" ? "" : dir}/${name}`;
  map.set(target, []);
  for (const e of src ?? []) {
    map.get(target)!.push(moved(e, to, target));
    if (isDirLike(e)) copyTree(from, e.locator, to, target, e.name);
  }
}

// ---- Sources (M3) ----

export const sources = (): Promise<SourceInfo[]> => (inTauri ? invoke<SourceInfo[]>("sources") : Promise.resolve(MOCK_SOURCES));

/** The list again whenever discovery or the user's changes alter it. */
export const onSourcesChanged = (handler: (list: SourceInfo[]) => void) => listen<SourceInfo[]>("sources_changed", handler);

/** Without ids: the user took over the whole source list (welcome window). */
export const markSeen = (ids?: string[]): Promise<void> => {
  if (inTauri) return invoke("mark_seen", { ids: ids ?? null });
  for (const s of MOCK_SOURCES) if (!ids || ids.includes(s.id)) s.new = false;
  mockEmit("sources_changed", [...MOCK_SOURCES]);
  return Promise.resolve();
};

export const setSourceOverride = (id: string, change: SourceOverride): Promise<void> => {
  if (inTauri) return invoke("set_source_override", { id, change });
  const s = MOCK_SOURCES.find((x) => x.id === id);
  if (s) {
    if (change.shell !== undefined) s.shell = change.shell;
    if (change.name !== undefined) s.name = change.name ?? s.id.split(":").pop()!;
    if (change.shown) s.autoHidden = false;
    if (change.hidden !== undefined || change.shown) s.hidden = !!change.hidden || s.autoHidden;
  }
  mockEmit("sources_changed", [...MOCK_SOURCES]);
  return Promise.resolve();
};

export const setSourceOrder = (ids: string[]): Promise<void> => (inTauri ? invoke("set_source_order", { ids }) : Promise.resolve());

// ---- Targets (D48) ----

/** A folder things are often copied or moved to. Without a name its folder's name shows. */
export interface Target {
  source: string;
  path: string;
  name?: string | null;
  /** Out of the source bar and the menus until "Show hidden". */
  hidden?: boolean;
}

let MOCK_TARGETS: Target[] = [{ source: "ssh:hetzner-box", path: "/home/inbox", name: "Document inbox" }];

export const targets = (): Promise<Target[]> => (inTauri ? invoke<Target[]>("targets") : Promise.resolve(MOCK_TARGETS));

/** The whole list in the user's order; the core keeps the same folder once. */
export const setTargets = (list: Target[]): Promise<void> => {
  if (inTauri) return invoke("set_targets", { targets: list });
  MOCK_TARGETS = list.filter((t, i) => list.findIndex((o) => o.source === t.source && o.path === t.path) === i);
  mockEmit("targets_changed", [...MOCK_TARGETS]);
  return Promise.resolve();
};

/** The list again after a change here or in sources.toml. */
export const onTargetsChanged = (handler: (list: Target[]) => void) => listen<Target[]>("targets_changed", handler);

export const addServer = (server: OwnServer): Promise<string> =>
  inTauri ? invoke<string>("add_server", { server }) : Promise.resolve(`ssh-own:mock-${Date.now()}`);

export const removeSource = (id: string): Promise<void> => (inTauri ? invoke("remove_source", { id }) : Promise.resolve());

/** Results come one by one through `onReach`; the promise ends when all are in. */
export async function checkReachability(): Promise<void> {
  if (inTauri) return invoke("check_reachability");
  await wait(400);
  mockEmit("source_reach", { id: "ssh:hetzner-box", reach: { state: "reachable" } });
  await wait(300);
  mockEmit("source_reach", { id: "ssh:build-01", reach: { state: "unreachable", reason: "timeout" } });
}

export const onReach = (handler: (r: { id: string; reach: Reach }) => void) => listen<{ id: string; reach: Reach }>("source_reach", handler);

export const onSourceStatus = (handler: (r: { id: string; status: SourceStatus }) => void) => listen<{ id: string; status: SourceStatus }>("source_status", handler);

export const checkKeys = (id: string): Promise<KeyReport> =>
  inTauri
    ? invoke<KeyReport>("check_keys", { id })
    : Promise.resolve({ agent: "running", agentKeys: 2, files: [], login: "agentKey", hostKnown: true, hints: [] });

export const parseConnectionInput = (text: string): Promise<ParsedInput | null> =>
  inTauri
    ? invoke<ParsedInput | null>("parse_connection_input", { text })
    : Promise.resolve(mockParse(text));

/** The preview's understanding of the field: user@host:port, enough to walk through the assistant. */
function mockParse(text: string): ParsedInput | null {
  const m = /^(?:([^@\s]+)@)?([^:@\s]+)(?::(\d+))?$/.exec(text.trim());
  if (!m) return null;
  return { alias: null, user: m[1] ?? null, host: m[2], port: m[3] ? Number(m[3]) : null, path: null, identityFile: null, proxyJump: null };
}

/** Runs the diagnosis chain; every step's start and end arrives at `onStep`. True: all steps passed. */
export async function diagnose(target: DiagnoseTarget, options: { writeTest: boolean; checkShell: boolean }, onStep: (r: StepReport) => void): Promise<boolean> {
  if (!inTauri) {
    // The preview: a Storage Box without a key fails at the log-in, to walk through "Set up a key"
    const noKey = target.kind === "input" && target.input.host.includes("storagebox") && !target.input.identityFile;
    for (const step of ["resolve", "connect", "banner", "hostKey", "login", "sftp", "listing"] as Step[]) {
      await wait(150);
      if (noKey && step === "login") {
        onStep({ step, state: "failed", error: mockError("authRequired", "no accepted method", "{host} accepted none of your keys and no password. It offers: {methods}.", { host: target.input.host, methods: "publickey, password" }) });
        for (const rest of ["sftp", "listing"] as Step[]) onStep({ step: rest, state: "skipped", detail: null });
        return false;
      }
      onStep({ step, state: "ok", detail: step === "listing" ? "/home · 12" : null });
    }
    return true;
  }
  const { Channel } = await import("@tauri-apps/api/core");
  const steps = new Channel<StepReport>();
  steps.onmessage = onStep;
  return invoke<boolean>("diagnose", { target, writeTest: options.writeTest, checkShell: options.checkShell, steps });
}

/** "Set up a key" (D37): what the run in the terminal will do. */
export interface KeySetupPlan {
  keyPath: string;
  /** The key is there already: the run only brings it to the server. */
  keyExists: boolean;
  /** A Hetzner Storage Box: `ssh-copy-id -s`. */
  storageBox: boolean;
  /** The commands as one would type them. */
  commands: string[];
}

/** The sentences the terminal shows, translated here (D12). */
export interface KeySetupTexts {
  title: string;
  stepKey: string;
  keyExists: string;
  keyExplain: string;
  stepCopy: string;
  copyExplain: string;
  stepAgent: string;
  agentExplain: string;
  done: string;
  failedKey: string;
  failedCopy: string;
  pressEnter: string;
}

/** Where the run is: "waiting", "keygen", "copy", "agent", "done" or "failed:<step>". */
export type KeySetupState = string;

export const keySetupPlan = (target: DiagnoseTarget, name: string): Promise<KeySetupPlan> =>
  inTauri
    ? invoke<KeySetupPlan>("key_setup_plan", { target, name })
    : Promise.resolve({
        keyPath: `~/.ssh/filedeck_${name}`,
        keyExists: false,
        storageBox: name.includes("storagebox"),
        commands: [`ssh-keygen -t ed25519 -f ~/.ssh/filedeck_${name}`, `ssh-copy-id -i ~/.ssh/filedeck_${name}.pub -p 22 user@host`, `ssh-add ~/.ssh/filedeck_${name}`],
      });

let mockKeyStart = 0;
/** Opens the terminal with the run; the job's step comes from `keySetupState`. */
export const keySetupStart = (target: DiagnoseTarget, name: string, texts: KeySetupTexts): Promise<string> => {
  if (inTauri) return invoke<string>("key_setup_start", { target, name, texts });
  mockKeyStart = Date.now();
  return Promise.resolve("mock");
};

export const keySetupState = (job: string): Promise<KeySetupState> => {
  if (inTauri) return invoke<KeySetupState>("key_setup_state", { job });
  // The preview walks through the steps, two seconds each
  const steps = ["waiting", "keygen", "copy", "agent", "done"];
  return Promise.resolve(steps[Math.min(steps.length - 1, Math.floor((Date.now() - mockKeyStart) / 2000))]);
};

/** Changes an own server (the assistant's "Edit"). */
export const updateServer = (id: string, server: OwnServer): Promise<void> => (inTauri ? invoke("update_server", { id, server }) : Promise.resolve());

export const sshConfigPreview = (block: HostBlock): Promise<{ text: string; beforeLine: number | null }> =>
  inTauri ? invoke("ssh_config_preview", { block }) : Promise.resolve({ text: `Host ${block.alias}\n    HostName ${block.hostname}\n`, beforeLine: null });

/** Adds the host to ~/.ssh/config; the path of the backup, if there was a file before. */
export const sshConfigAppend = (block: HostBlock): Promise<string | null> => (inTauri ? invoke("ssh_config_append", { block }) : Promise.resolve(null));

// ---- Proton Drive (M4) ----

/** `cli` null: no proton-drive CLI found. */
export const protonStatus = (): Promise<{ cli: string | null; status: SourceStatus }> =>
  inTauri ? invoke("proton_status") : Promise.resolve({ cli: "~/apps/proton-drive", status: { state: "ready" } });

/** Runs `auth login` (the browser opens); every line of the CLI arrives at `onLine`. */
export async function protonLogin(onLine: (line: string) => void): Promise<void> {
  if (!inTauri) {
    onLine("Open https://account.proton.me/… to sign in.");
    return;
  }
  const { Channel } = await import("@tauri-apps/api/core");
  const lines = new Channel<string>();
  lines.onmessage = onLine;
  return invoke("proton_login", { lines });
}

export const protonLoginCancel = (): Promise<void> => (inTauri ? invoke("proton_login_cancel") : Promise.resolve());

// ---- Questions of the core (host key, password, conflict …) ----

export const onAsk = (handler: (r: AskRequest) => void) => listen<AskRequest>("ask", handler);

/** The mock's open questions and what waits for their answers. */
const mockAnswers = new Map<number, (a: AnswerOut) => void>();
let mockAskId = 1;
function mockAsk(question: Question): Promise<AnswerOut> {
  const id = mockAskId++;
  return new Promise((resolve) => {
    mockAnswers.set(id, resolve);
    mockEmit("ask", { id, question });
  });
}

export const answer = (id: number, a: AnswerOut): Promise<boolean> => {
  if (inTauri) return invoke<boolean>("answer", { id, answer: a });
  mockAnswers.get(id)?.(a);
  mockAnswers.delete(id);
  return Promise.resolve(true);
};

// ---- Files (M6) ----

export const sourceCapabilities = (id: string): Promise<Capabilities> =>
  inTauri
    ? invoke<Capabilities>("source_capabilities", { id })
    : Promise.resolve({
        localPaths: id.startsWith("local:"),
        serverCopy: true,
        serverMove: true,
        trash: !id.startsWith("ssh"),
        dirSize: true,
        checksum: id.startsWith("local:"),
        terminal: !id.startsWith("proton"),
        versions: id.startsWith("proton"),
      });

export const openInFileManager = (id: string, dir: string): Promise<void> =>
  inTauri ? invoke("open_in_file_manager", { id, dir }) : (console.info("open in file manager", id, dir), Promise.resolve());

export const openTerminal = (id: string, dir: string): Promise<void> =>
  inTauri ? invoke("open_terminal", { id, dir }) : (console.info("open terminal", id, dir), Promise.resolve());

export const connectSource = (id: string): Promise<void> =>
  inTauri ? invoke("connect_source", { id }) : (id.startsWith("rclone:") && mockEmit("source_status", { id, status: { state: "ready" } }), Promise.resolve());

export const sourceRoot = (id: string): Promise<string> => (inTauri ? invoke<string>("source_root", { id }) : Promise.resolve(ROOTS[id] ?? "/"));

/** Lists `dir`; the entries arrive in batches at `onBatch`. */
export async function listDir(id: string, dir: string, onBatch: (batch: FileEntry[]) => void): Promise<void> {
  if (inTauri) {
    const { Channel } = await import("@tauri-apps/api/core");
    const batches = new Channel<FileEntry[]>();
    batches.onmessage = onBatch;
    return invoke("list_dir", { id, dir, batches });
  }
  await wait(id.startsWith("ssh") ? 600 : id.startsWith("proton") ? 500 : 60);
  if (id === "ssh:build-01") throw mockError("timeout", "no answer from 10.0.0.7:22", "{host} does not answer. Check the network, a VPN or a firewall.", { host: "10.0.0.7" });
  const list = mockFolder(id, dir);
  if (!list) throw mockError("notFound", `${dir}: no such folder`);
  for (let i = 0; i < Math.max(1, list.length); i += 500) {
    onBatch(list.slice(i, i + 500));
    if (list.length > 500) await wait(5);
  }
}

/** Folder statistics (stats.rs): counts so far now and then, the whole at the end. */
export interface DirStats {
  direct: number;
  directDirs: number;
  files: number;
  dirs: number;
  links: number;
  others: number;
  depth: number;
  bytes: number;
  largest: { locator: string; size: number } | null;
  linksOut: { link: string; target: string }[];
  linksOutCount: number;
  unreadable: string[];
  unreadableCount: number;
  scanned: number;
  done: boolean;
}

let statsJob = 0;

/** Starts counting; `cancel` stops it (the promise then fails with kind "cancelled"). */
export function dirStats(id: string, dir: string, onProgress: (s: DirStats) => void): { done: Promise<DirStats>; cancel: () => void } {
  const job = ++statsJob;
  if (inTauri) {
    const done = import("@tauri-apps/api/core").then(({ Channel }) => {
      const progress = new Channel<DirStats>();
      progress.onmessage = onProgress;
      return invoke<DirStats>("dir_stats", { id, dir, job, progress });
    });
    return { done, cancel: () => void invoke("dir_stats_cancel", { job }) };
  }
  // The mock counts up for two seconds, so the waiting can be seen
  let stopped = false;
  const done = (async () => {
    const s: DirStats = { direct: 7, directDirs: 3, files: 0, dirs: 0, links: 0, others: 0, depth: 0, bytes: 0, largest: null, linksOut: [], linksOutCount: 0, unreadable: [], unreadableCount: 0, scanned: 0, done: false };
    for (let i = 1; i <= 12; i++) {
      await wait(170);
      if (stopped) throw mockError("cancelled", "cancelled");
      Object.assign(s, { files: i * 913, dirs: i * 41, links: i, bytes: i * 734_003_200, depth: Math.min(9, 2 + i), scanned: i * 41 });
      onProgress({ ...s });
    }
    return {
      ...s,
      largest: { locator: `${dir}/Videos/Urlaub-2025.mkv`, size: 4_294_967_296 },
      linksOut: [
        { link: `${dir}/aktuell`, target: "/srv/releases/2026-11" },
        { link: `${dir}/node_modules/.bin/tsc`, target: "../../../shared/typescript/bin/tsc" },
      ],
      linksOutCount: 2,
      unreadable: [`${dir}/.cache/root-only`],
      unreadableCount: 1,
      done: true,
    };
  })();
  return { done, cancel: () => void (stopped = true) };
}

export const statEntry = (id: string, at: string): Promise<FileEntry> => {
  if (inTauri) return invoke<FileEntry>("stat_entry", { id, at });
  const dir = at.slice(0, at.lastIndexOf("/")) || "/";
  const found = mockFolder(id, dir)?.find((e) => e.locator === at);
  return found ? Promise.resolve(found) : Promise.reject(mockError("notFound", at));
};

const parentOf = (at: string) => at.slice(0, at.lastIndexOf("/")) || "/";

/** A remote source answers late in the preview, as a slow server does (to see the waiting, D47). */
const mockLatency = (id: string) => wait(id.startsWith("local") ? 20 : 900);

export async function makeFolder(id: string, parent: string, name: string): Promise<FileEntry> {
  if (inTauri) return invoke<FileEntry>("make_folder", { id, parent, name });
  await mockLatency(id);
  const list = mockFolder(id, parent)!;
  if (list.some((e) => e.name === name)) throw mockError("alreadyExists", name, "“{name}” already exists here.", { name });
  const e = entry(id, parent, name, "dir", null, now);
  list.push(e);
  fs.get(id)!.set(e.locator, []);
  mockEmit("dir_changed", { source: id, dir: parent });
  return e;
}

export async function makeFile(id: string, parent: string, name: string): Promise<FileEntry> {
  if (inTauri) return invoke<FileEntry>("make_file", { id, parent, name });
  await mockLatency(id);
  const list = mockFolder(id, parent)!;
  if (list.some((e) => e.name === name)) throw mockError("alreadyExists", name, "“{name}” already exists here.", { name });
  const e = entry(id, parent, name, "file", 0, now);
  list.push(e);
  mockEmit("dir_changed", { source: id, dir: parent });
  return e;
}

export async function renameEntry(id: string, at: string, name: string): Promise<void> {
  if (inTauri) return invoke("rename_entry", { id, at, name });
  await mockLatency(id);
  const dir = parentOf(at);
  const list = mockFolder(id, dir)!;
  if (list.some((e) => e.name === name)) throw mockError("alreadyExists", name, "“{name}” already exists here.", { name });
  const i = list.findIndex((e) => e.locator === at);
  list[i] = moved(list[i], id, dir, name);
  mockEmit("dir_changed", { source: id, dir });
}

export async function deleteEntries(id: string, items: string[], mode: "trash" | "permanent"): Promise<void> {
  if (inTauri) return invoke("delete_entries", { id, items, mode });
  for (const at of items) {
    const dir = parentOf(at);
    const list = mockFolder(id, dir)!;
    list.splice(
      list.findIndex((e) => e.locator === at),
      1,
    );
    mockEmit("dir_changed", { source: id, dir });
  }
}

/** How far the copy of a remote file for "open with" is; `total` is null when the source does not tell. */
export interface FetchProgress {
  done: number;
  total: number | null;
}

let fetchJob = 0;

/** Viewing or editing (D35): FileDeck keeps a program for each, per kind of file. */
export type Role = "view" | "edit";

export interface App {
  /** Desktop file id, e.g. `org.gnome.TextEditor.desktop` */
  id: string;
  name: string;
  /** Registered for exactly this type, not just a broader one such as `text/plain` */
  recommended: boolean;
  /** Chosen in FileDeck before, for any kind of file */
  used: boolean;
}

export interface FileApps {
  /** The kind of file a choice is remembered for, e.g. `*.md` */
  kind: string;
  mime: string;
  /** The system's default program for the type */
  system: App | null;
  /** `chosen`: picked in FileDeck, else it is the system's default */
  view: { app: App | null; chosen: boolean };
  edit: { app: App | null; chosen: boolean };
  /** Every program installed for the type, the system's default first */
  candidates: App[];
}

const mockApps: App[] = [
  { id: "org.gnome.TextEditor.desktop", name: "Text Editor", recommended: true, used: false },
  { id: "code.desktop", name: "Visual Studio Code", recommended: false, used: false },
  { id: "org.gnome.eog.desktop", name: "Image Viewer", recommended: false, used: false },
];
const mockChoices: Record<Role, Record<string, string>> = { view: {}, edit: {} };
const kindOf = (name: string) => (name.lastIndexOf(".") > 0 ? `*${name.slice(name.lastIndexOf(".")).toLowerCase()}` : name);

/** The programs for a kind of file. `path` is given for local files: their content can tell the type. */
export function fileApps(name: string, path: string | null): Promise<FileApps> {
  if (inTauri) return invoke("file_apps", { name, path });
  const kind = kindOf(name);
  const pick = (role: Role) => {
    const app = mockApps.find((a) => a.id === mockChoices[role][kind]);
    return { app: app ?? mockApps[0], chosen: !!app };
  };
  return Promise.resolve({ kind, mime: "text/plain", system: mockApps[0], view: pick("view"), edit: pick("edit"), candidates: mockApps });
}

/** Remembers a program for viewing or editing this kind of file; `null`: the system's default. */
export function chooseFileApp(name: string, role: Role, app: string | null): Promise<void> {
  if (inTauri) return invoke("choose_file_app", { name, role, app });
  if (app) mockChoices[role][kindOf(name)] = app;
  else delete mockChoices[role][kindOf(name)];
  return Promise.resolve();
}

/** Opens in the program for the role. `done` tells whether a remote file was copied into the cache
 *  (D16); `cancel` stops the copy (the promise then fails with kind "cancelled"). */
export function openEntry(id: string, at: string, role: Role, onProgress: (p: FetchProgress) => void): { done: Promise<boolean>; cancel: () => void } {
  const job = ++fetchJob;
  if (inTauri) {
    const done = import("@tauri-apps/api/core").then(({ Channel }) => {
      const progress = new Channel<FetchProgress>();
      progress.onmessage = onProgress;
      return invoke<boolean>("open_entry", { id, at, role, job, progress });
    });
    return { done, cancel: () => void invoke("open_entry_cancel", { job }) };
  }
  if (id.startsWith("local:")) return { done: Promise.resolve(false), cancel: () => {} };
  // The preview's download: twelve steps, so the waiting can be seen
  let stopped = false;
  const name = at.slice(at.lastIndexOf("/") + 1);
  const total = 8_400_000;
  const done = (async () => {
    for (let i = 1; i <= 12; i++) {
      await wait(150);
      if (stopped) throw mockError("cancelled", "cancelled");
      onProgress({ done: Math.round((total * i) / 12), total });
    }
    setTimeout(() => mockEmit("opened_changed", { key: `${id}|${at}`, source: id, locator: at, name, local: `~/.cache/filedeck/open/${name}`, changed: true }), 2500);
    return true;
  })();
  return { done, cancel: () => void (stopped = true) };
}

export const uploadOpened = (key: string): Promise<number> => {
  if (inTauri) return invoke<number>("upload_opened", { key });
  const [source, locator] = key.split("|");
  const name = locator.slice(locator.lastIndexOf("/") + 1);
  return transfer({ kind: "copy", items: [{ source: "local:opened", locator: `/cache/${name}` }], target: { source, locator: parentOf(locator) }, onConflict: "overwrite" });
};

export const keepOpened = (key: string): Promise<void> => (inTauri ? invoke("keep_opened", { key }) : Promise.resolve());

export const openedChanged = (): Promise<OpenedFile[]> => (inTauri ? invoke<OpenedFile[]>("opened_changed") : Promise.resolve([]));

export const onOpenedChanged = (handler: (f: OpenedFile) => void) => listen<OpenedFile>("opened_changed", handler);

export const onDirChanged = (handler: (r: { source: string; dir: string }) => void) => listen<{ source: string; dir: string }>("dir_changed", handler);

// ---- Transfers (M5) ----

export const onJobUpdated = (handler: (job: JobInfo) => void) => listen<JobInfo>("job_updated", handler);

let mockJobId = 1;
const mockCancelled = new Set<number>();

/** The preview's transfer: asks on a conflict, moves along in about two seconds, copies in memory. */
async function mockTransfer(id: number, request: JobRequest) {
  const job: JobInfo = {
    id,
    kind: request.kind,
    items: request.items.map((i) => i.locator.slice(i.locator.lastIndexOf("/") + 1)),
    sources: [...new Set(request.items.map((i) => i.source))],
    target: request.target,
    state: { state: "running" },
    routes: [request.items[0]?.source === request.target.source ? "server" : request.items[0]?.source.startsWith("local") || request.target.source.startsWith("local") ? "direct" : "bridge"],
    bytesDone: 0,
    bytesTotal: 0,
    filesDone: 0,
    filesTotal: request.items.length,
    current: null,
    skipped: [],
    failed: [],
  };
  const emit = () => mockEmit("job_updated", { ...job });
  const targetList = mockFolder(request.target.source, request.target.locator) ?? [];
  const plan: { item: Endpoint; e: FileEntry; name: string }[] = [];
  let forAll: Resolution | null = request.onConflict ?? null;
  for (const [n, item] of request.items.entries()) {
    const e = mockFolder(item.source, parentOf(item.locator))?.find((x) => x.locator === item.locator) ?? entry(item.source, parentOf(item.locator), job.items[n], "file", 1000, now);
    let name = e.name;
    const old = targetList.find((x) => x.name === e.name);
    if (old) {
      let r = forAll;
      if (!r) {
        const a = await mockAsk({
          kind: "conflict",
          job: id,
          name: e.name,
          targetSource: request.target.source,
          targetDir: request.target.locator,
          isDir: isDirLike(e),
          newSize: e.size,
          newModified: e.modified,
          oldSize: old.size,
          oldModified: old.modified,
          more: request.items.length - n - 1,
        });
        if (a.kind !== "resolve") {
          job.state = { state: "cancelled" };
          return emit();
        }
        r = a.resolution;
        if (a.forAll) forAll = r;
      }
      if (r === "skip") {
        job.skipped.push({ name: e.name, error: mockError("alreadyExists", e.name) });
        continue;
      }
      if (r === "keepBoth") {
        const dot = e.name.lastIndexOf(".");
        for (let k = 2; ; k++) {
          name = dot > 0 ? `${e.name.slice(0, dot)} (${k})${e.name.slice(dot)}` : `${e.name} (${k})`;
          if (!targetList.some((x) => x.name === name)) break;
        }
      } else targetList.splice(targetList.indexOf(old), 1);
    }
    plan.push({ item, e, name });
  }
  job.bytesTotal = plan.reduce((s, p) => s + (p.e.size ?? 0), 0);
  emit();
  for (let step = 1; step <= 20; step++) {
    await wait(100);
    if (mockCancelled.has(id)) {
      job.state = { state: "cancelled" };
      return emit();
    }
    job.bytesDone = Math.round((job.bytesTotal * step) / 20);
    job.current = plan[Math.min(plan.length - 1, Math.floor((step / 20) * plan.length))]?.name ?? null;
    emit();
  }
  for (const p of plan) {
    targetList.push(moved(p.e, request.target.source, request.target.locator, p.name));
    if (isDirLike(p.e)) copyTree(p.item.source, p.e.locator, request.target.source, request.target.locator, p.name);
    if (request.kind === "move") {
      const list = mockFolder(p.item.source, parentOf(p.item.locator));
      list?.splice(list.indexOf(p.e), 1);
      mockEmit("dir_changed", { source: p.item.source, dir: parentOf(p.item.locator) });
    }
  }
  job.filesDone = plan.length;
  job.current = null;
  job.state = { state: "done" };
  emit();
  mockEmit("dir_changed", { source: request.target.source, dir: request.target.locator });
}

export function transfer(request: JobRequest): Promise<number> {
  if (inTauri) return invoke<number>("transfer", { request });
  const id = mockJobId++;
  mockEmit("job_updated", {
    id,
    kind: request.kind,
    items: request.items.map((i) => i.locator.slice(i.locator.lastIndexOf("/") + 1)),
    sources: [],
    target: request.target,
    state: { state: "waiting" },
    routes: [],
    bytesDone: 0,
    bytesTotal: 0,
    filesDone: 0,
    filesTotal: request.items.length,
    current: null,
    skipped: [],
    failed: [],
  } satisfies JobInfo);
  void mockTransfer(id, request);
  return Promise.resolve(id);
}

export const cancelJob = (id: number): Promise<void> => {
  if (inTauri) return invoke("cancel_job", { id });
  mockCancelled.add(id);
  return Promise.resolve();
};

export const retryJob = (id: number): Promise<void> => (inTauri ? invoke("retry_job", { id }) : Promise.resolve());

export const jobs = (): Promise<JobInfo[]> => (inTauri ? invoke<JobInfo[]>("jobs") : Promise.resolve([]));

export const clearJobs = (): Promise<void> => (inTauri ? invoke("clear_jobs") : Promise.resolve());
