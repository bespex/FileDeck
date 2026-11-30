// Jobs as the engine reports them, and opened remote files that changed (D16).

import * as be from "../backend";
import type { JobInfo, JobKind, OpenedFile } from "../backend";
import { store } from "./store";

export interface TransfersState {
  jobs: JobInfo[];
  opened: OpenedFile[];
}

export const transfersStore = store<TransfersState>({ jobs: [], opened: [] });

/** Called when a job is submitted: the bar opens if it may (App decides). */
export const submitted = store<number>(0);

let started = false;
export function startTransfers() {
  if (started) return;
  started = true;
  void be.jobs().then((jobs) => transfersStore.set((s) => ({ ...s, jobs })));
  void be.openedChanged().then((opened) => transfersStore.set((s) => ({ ...s, opened })));
  void be.onJobUpdated((job) =>
    transfersStore.set((s) => {
      const i = s.jobs.findIndex((j) => j.id === job.id);
      const jobs = i < 0 ? [...s.jobs, job] : s.jobs.map((j) => (j.id === job.id ? job : j));
      return { ...s, jobs };
    }),
  );
  void be.onOpenedChanged((f) => transfersStore.set((s) => ({ ...s, opened: [...s.opened.filter((o) => o.key !== f.key), f] })));
}

export async function startJob(kind: JobKind, items: be.Endpoint[], target: be.Endpoint) {
  if (items.length === 0) return;
  await be.transfer({ kind, items, target });
  submitted.set((n) => n + 1);
}

export const running = (s: TransfersState) => s.jobs.filter((j) => j.state.state === "running" || j.state.state === "waiting").length;

export function clearFinished() {
  void be.clearJobs();
  transfersStore.set((s) => ({ ...s, jobs: s.jobs.filter((j) => j.state.state === "running" || j.state.state === "waiting") }));
}

export function dismissOpened(key: string, upload: boolean) {
  void (upload ? be.uploadOpened(key).then(() => submitted.set((n) => n + 1)) : be.keepOpened(key));
  transfersStore.set((s) => ({ ...s, opened: s.opened.filter((o) => o.key !== key) }));
}
