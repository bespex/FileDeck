// The source bar's sources with what is known about each: reachable at start (D10), the provider's status,
// Proton's sign-in. Recent folders per source for dropping in the source bar (D4).

import * as be from "../backend";
import type { Reach, SourceInfo, SourceStatus } from "../backend";
import { store } from "./store";

export interface SourcesState {
  list: SourceInfo[];
  reach: Record<string, Reach>;
  status: Record<string, SourceStatus>;
  showHidden: boolean;
  /** Per source: the folders opened last, newest first (D4). */
  recent: Record<string, string[]>;
}

export const sourcesStore = store<SourcesState>({ list: [], reach: {}, status: {}, showHidden: false, recent: {} });

export const sourceById = (id: string) => sourcesStore.get().list.find((s) => s.id === id);

/** The dot of a source in the source bar: what it means (docs/gestaltung.md, rule 2). */
export type Dot = "ok" | "busy" | "needs" | "error" | "off" | "unknown";

export function dotOf(s: SourceInfo, state: SourcesState): Dot {
  if (s.origin.type === "gone") return "error";
  const status = state.status[s.id];
  if (status) {
    switch (status.state) {
      case "ready":
      case "reachable":
        return "ok";
      case "connecting":
        return "busy";
      case "needsUser":
        return "needs";
      case "failed":
      case "unreachable":
        return "error";
      case "notConnected":
        break;
    }
  }
  if (s.group === "local") return "ok";
  const reach = state.reach[s.id];
  if (reach?.state === "reachable") return "off";
  if (reach?.state === "unreachable") return "error";
  return "unknown";
}

let started = false;

/** Loads the sources and follows every change; tests reachability once (D10). */
export async function startSources() {
  if (started) return;
  started = true;
  const ui = await be.uiState().catch(() => ({}) as Record<string, unknown>);
  sourcesStore.set((s) => ({ ...s, recent: (ui.recent as Record<string, string[]>) ?? {}, showHidden: !!ui.showHidden }));
  sourcesStore.set((s) => ({ ...s, list: [] }));
  const list = await be.sources().catch(() => []);
  sourcesStore.set((s) => ({ ...s, list }));
  void be.onSourcesChanged((list) => sourcesStore.set((s) => ({ ...s, list })));
  void be.onReach(({ id, reach }) => sourcesStore.set((s) => ({ ...s, reach: { ...s.reach, [id]: reach } })));
  void be.onSourceStatus(({ id, status }) => sourcesStore.set((s) => ({ ...s, status: { ...s.status, [id]: status } })));
  void be.checkReachability().catch(() => {});
  // rclone remotes: one look each, so an expired sign-in shows in the source bar at once
  for (const s of list.filter((s) => s.origin.type === "rclone")) void be.connectSource(s.id).catch(() => {});
  if (list.some((s) => s.origin.type === "cloud")) {
    void be
      .protonStatus()
      .then(({ status }) => sourcesStore.set((s) => ({ ...s, status: { ...s.status, "proton:default": status } })))
      .catch(() => {});
  }
}

export function setShowHidden(show: boolean) {
  sourcesStore.set((s) => ({ ...s, showHidden: show }));
  void be.setUiState("showHidden", show);
}

/** Notes `dir` as the newest folder of `source` (five are kept). */
export function noteRecent(source: string, dir: string) {
  sourcesStore.set((s) => {
    const list = [dir, ...(s.recent[source] ?? []).filter((d) => d !== dir)].slice(0, 5);
    const recent = { ...s.recent, [source]: list };
    void be.setUiState("recent", recent);
    return { ...s, recent };
  });
}

/** Where a drop on a source goes (D4): its last opened folder, else its start folder. */
export async function dropFolderOf(source: string): Promise<string> {
  return sourcesStore.get().recent[source]?.[0] ?? (await be.sourceRoot(source));
}
