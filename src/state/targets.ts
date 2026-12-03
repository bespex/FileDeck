// Targets (D48): folders on any source that things are often copied or moved to, like a document inbox.
// Sending to one needs no pane on its source: the transfer engine reaches every source by itself.

import * as be from "../backend";
import type { Target } from "../backend";
import { t } from "../i18n";
import { store } from "./store";
import { sourceById } from "./sources";

export const targetsStore = store<Target[]>([]);

let started = false;

export async function startTargets() {
  if (started) return;
  started = true;
  void be.onTargetsChanged((list) => targetsStore.set(list));
  targetsStore.set(await be.targets().catch(() => []));
}

const same = (a: Target, source: string, path: string) => a.source === source && a.path === path;

export const targetAt = (source: string, path: string) => targetsStore.get().find((x) => same(x, source, path));

/** Its own name, else the folder's (the root of a source: the source's name). */
export function targetName(x: Target): string {
  if (x.name) return x.name;
  const tail = x.path.slice(x.path.lastIndexOf("/") + 1);
  return tail || (sourceById(x.source)?.name ?? x.source);
}

/** Where it is, for a second line or a tooltip: source and folder. */
export const targetPlace = (x: Target) => `${sourceById(x.source)?.name ?? x.source}: ${x.path}`;

/** Whether the target can be used now: its source is still known. */
export function targetUsable(x: Target): boolean {
  const s = sourceById(x.source);
  return !!s && s.origin.type !== "gone";
}

function save(list: Target[]) {
  // Shown at once; the core's answer (targets_changed) confirms it
  targetsStore.set(list);
  void be.setTargets(list).catch(() => void be.targets().then((l) => targetsStore.set(l)));
}

export function toggleTarget(source: string, path: string) {
  const list = targetsStore.get();
  save(targetAt(source, path) ? list.filter((x) => !same(x, source, path)) : [...list, { source, path }]);
}

export function renameTarget(x: Target, name: string) {
  const clean = name.trim();
  save(targetsStore.get().map((o) => (same(o, x.source, x.path) ? { ...o, name: clean && clean !== targetName({ ...o, name: null }) ? clean : null } : o)));
}

export function toggleHideTarget(x: Target) {
  save(targetsStore.get().map((o) => (same(o, x.source, x.path) ? { ...o, hidden: !o.hidden } : o)));
}

export function removeTarget(x: Target) {
  save(targetsStore.get().filter((o) => !same(o, x.source, x.path)));
}

/** One step up or down in the user's order. */
export function moveTarget(x: Target, by: -1 | 1) {
  const list = [...targetsStore.get()];
  const i = list.findIndex((o) => same(o, x.source, x.path));
  const j = i + by;
  if (i < 0 || j < 0 || j >= list.length) return;
  [list[i], list[j]] = [list[j], list[i]];
  save(list);
}

/** The menu label of a target for the submenus "Copy to" and "Move to". */
export const targetLabel = (x: Target) => (targetUsable(x) ? targetName(x) : `${targetName(x)} (${t("source missing")})`);
