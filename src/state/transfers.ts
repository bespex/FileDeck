// Jobs as the engine reports them, and opened remote files that changed (D16).

import * as be from "../backend";
import type { JobInfo, JobKind, OpenedFile } from "../backend";
import { store } from "./store";

export interface TransfersState {
  jobs: JobInfo[];
  opened: OpenedFile[];
}

export const transfersStore = store<TransfersState>({ jobs: [], opened: [] });

/**
 * Counts news for the transfer bar: a job submitted, a job changing its state (not its progress), an opened
 * file that changed (D16). Each one shows the folded bar again, if there is room (App decides, D43).
 */
export const changed = store<number>(0);
const news = () => changed.set((n) => n + 1);

let started = false;
export function startTransfers() {
  if (started) return;
  started = true;
  void be.jobs().then((jobs) => transfersStore.set((s) => ({ ...s, jobs })));
  void be.openedChanged().then((opened) => transfersStore.set((s) => ({ ...s, opened })));
  void be.onJobUpdated((job) => {
    const old = transfersStore.get().jobs.find((j) => j.id === job.id);
    transfersStore.set((s) => {
      const jobs = old ? s.jobs.map((j) => (j.id === job.id ? job : j)) : [...s.jobs, job];
      return { ...s, jobs };
    });
    // Progress alone is no news; a new job or a new state (running, done, failed) is
    if (!old || old.state.state !== job.state.state) news();
  });
  void be.onOpenedChanged((f) => {
    transfersStore.set((s) => ({ ...s, opened: [...s.opened.filter((o) => o.key !== f.key), f] }));
    news();
  });
}

export async function startJob(kind: JobKind, items: be.Endpoint[], target: be.Endpoint) {
  if (items.length === 0) return;
  await be.transfer({ kind, items, target });
  news();
}

export const running = (s: TransfersState) => s.jobs.filter((j) => j.state.state === "running" || j.state.state === "waiting").length;

export function clearFinished() {
  void be.clearJobs();
  transfersStore.set((s) => ({ ...s, jobs: s.jobs.filter((j) => j.state.state === "running" || j.state.state === "waiting") }));
}

export function dismissOpened(key: string, upload: boolean) {
  void (upload ? be.uploadOpened(key).then(news) : be.keepOpened(key));
  transfersStore.set((s) => ({ ...s, opened: s.opened.filter((o) => o.key !== key) }));
}
