import { ArrowLeftRight, ArrowRight, Check, PanelRightClose, RotateCw, Upload, X } from "lucide-react";
import { useEffect, useState } from "react";
import * as be from "../backend";
import type { JobInfo } from "../backend";
import { formatSize } from "../format";
import { plural, t } from "../i18n";
import { sourceName } from "../state/deck";
import { useStore } from "../state/store";
import { clearFinished, dismissOpened, running, transfersStore } from "../state/transfers";
import { hintText } from "./Pane";

function stateWord(job: JobInfo): { text: string; cls: string } {
  switch (job.state.state) {
    case "waiting":
      return { text: t("Waiting"), cls: "text-ink-3" };
    case "running":
      return { text: t("Running"), cls: "text-info" };
    case "done":
      return { text: t("Done"), cls: "text-ok" };
    case "cancelled":
      return { text: t("Cancelled"), cls: "text-ink-3" };
    case "failed":
      return { text: t("Failed"), cls: "text-danger" };
  }
}

/** One job: what, from where to where, how far; details on demand (rule 3). */
function JobRow({ job }: { job: JobInfo }) {
  // A failed job shows what failed at once: the reason is what one wants to see
  const [open, setOpen] = useState(job.state.state === "failed" && job.failed.length > 0);
  const failedNow = job.state.state === "failed" && job.failed.length > 0;
  useEffect(() => {
    if (failedNow) setOpen(true);
  }, [failedNow]);
  const word = stateWord(job);
  const live = job.state.state === "running" || job.state.state === "waiting";
  const known = job.bytesTotal > 0;
  const share = known ? Math.min(100, Math.round((job.bytesDone / job.bytesTotal) * 100)) : 0;
  const title = job.items.length > 1 ? t("{first} and {n} more", { first: job.items[0], n: job.items.length - 1 }) : (job.items[0] ?? "");
  const from = job.sources.map(sourceName).join(", ");
  return (
    <li
      tabIndex={0}
      className="border-b border-line px-3 py-2 outline-none focus-visible:bg-hover"
      onKeyDown={(e) => {
        if (e.key === "Delete" && live) void be.cancelJob(job.id);
        else if (e.key.toLowerCase() === "r" && (job.state.state === "failed" || job.state.state === "cancelled")) void be.retryJob(job.id);
        else if (e.key === "ArrowDown") (e.currentTarget.nextElementSibling as HTMLElement | null)?.focus();
        else if (e.key === "ArrowUp") (e.currentTarget.previousElementSibling as HTMLElement | null)?.focus();
        else return;
        e.preventDefault();
      }}
    >
      <div className="flex items-center gap-2">
        <span className="min-w-0 flex-1 truncate text-sm text-ink" title={title}>
          {title}
        </span>
        <span className={`shrink-0 text-xs ${word.cls}`}>{word.text}</span>
        {live && (
          <button type="button" title={t("Cancel")} aria-label={t("Cancel")} onClick={() => void be.cancelJob(job.id)} className="rounded-sx-s p-0.5 text-ink-3 hover:text-ink">
            <X size={14} aria-hidden />
          </button>
        )}
        {(job.state.state === "failed" || job.state.state === "cancelled") && (
          <button type="button" title={t("Try again")} aria-label={t("Try again")} onClick={() => void be.retryJob(job.id)} className="rounded-sx-s p-0.5 text-ink-3 hover:text-ink">
            <RotateCw size={14} aria-hidden />
          </button>
        )}
      </div>
      <div className="mt-0.5 flex items-center gap-1 text-xs text-ink-3">
        <span className="truncate">{from}</span>
        <ArrowRight size={11} className="shrink-0" aria-hidden />
        <span className="truncate">{sourceName(job.target.source)}</span>
        <span className="flex-1" />
        <span className="shrink-0">{job.kind === "move" ? t("move") : t("copy")}</span>
      </div>
      {job.state.state === "running" && (
        <>
          <div className="mt-1.5 h-1 overflow-hidden rounded-full bg-hover">
            {known ? <div className="h-full bg-info transition-[width]" style={{ width: `${share}%` }} /> : <div className="h-full w-1/3 animate-pulse bg-info" />}
          </div>
          <div className="mt-1 flex justify-between text-[11px] text-ink-3 tabular-nums">
            <span className="truncate">{job.current ?? ""}</span>
            <span className="shrink-0">{known ? `${formatSize(job.bytesDone)} / ${formatSize(job.bytesTotal)}` : plural(job.filesDone, "file")}</span>
          </div>
        </>
      )}
      {job.state.state === "failed" && <p className="mt-1 text-xs text-danger">{hintText(job.state.error)}</p>}
      {(job.failed.length > 0 || job.skipped.length > 0) && (
        <button type="button" onClick={() => setOpen(!open)} className="mt-1 text-xs text-ink-3 hover:text-ink">
          {[job.failed.length ? t("{n} failed", { n: job.failed.length }) : "", job.skipped.length ? t("{n} skipped", { n: job.skipped.length }) : ""].filter(Boolean).join(" · ")}
        </button>
      )}
      {open && (
        <ul className="mt-1 space-y-0.5 text-xs">
          {[...job.failed.map((n) => ({ ...n, cls: "text-danger" })), ...job.skipped.map((n) => ({ ...n, cls: "text-ink-3" }))].map((n, i) => (
            <li key={i} className={n.cls}>
              <span className="text-ink-2">{n.name}</span> – {hintText(n.error)}
            </li>
          ))}
        </ul>
      )}
    </li>
  );
}

/** The status line at the foot of the bar, as high as the key bar under the Deck: what is going on, in numbers. */
function StatusLine({ jobs, busy }: { jobs: JobInfo[]; busy: number }) {
  const failed = jobs.filter((j) => j.state.state === "failed").length;
  const done = jobs.filter((j) => j.state.state === "done").length;
  const parts = [
    busy > 0 ? { text: t("{n} running", { n: busy }), cls: "text-info" } : null,
    done > 0 ? { text: t("{n} done", { n: done }), cls: "" } : null,
    failed > 0 ? { text: t("{n} failed", { n: failed }), cls: "text-danger" } : null,
  ].filter((p) => p !== null);
  return (
    <div role="status" className="flex h-7 shrink-0 items-center gap-3 border-t border-line px-3 text-xs text-ink-3 select-none">
      {parts.length === 0 ? (
        <span>{t("Nothing running")}</span>
      ) : (
        parts.map((p) => (
          <span key={p.text} className={p.cls}>
            {p.text}
          </span>
        ))
      )}
    </div>
  );
}

/** The transfer bar: open, or folded to a slim bar with symbol and badge – never to nothing. */
export function Transfers({ open, onToggle, overlay }: { open: boolean; onToggle: () => void; overlay: boolean }) {
  const state = useStore(transfersStore);
  const busy = running(state);
  const finished = state.jobs.some((j) => j.state.state !== "running" && j.state.state !== "waiting");
  if (!open) {
    return (
      <aside aria-label={t("Transfers")} data-area="transfers" className="sx-chrome fd-side flex h-full flex-col items-center py-2">
        <button type="button" onClick={onToggle} title={t("Show transfers")} aria-label={t("Show transfers")} className="relative rounded-sx-m p-1.5 text-ink-2 hover:bg-hover hover:text-ink">
          <ArrowLeftRight size={16} aria-hidden />
          {(busy > 0 || state.opened.length > 0) && (
            <span className="absolute -top-1 -right-1 min-w-4 rounded-full bg-info px-1 text-[10px] leading-4 text-on-accent">{busy + state.opened.length}</span>
          )}
        </button>
      </aside>
    );
  }
  return (
    <aside aria-label={t("Transfers")} data-area="transfers" tabIndex={-1} className={`sx-chrome fd-side flex h-full min-w-0 flex-col text-ink outline-none ${overlay ? "fd-float" : ""}`}>
      <div className="flex h-10 shrink-0 items-center gap-2 border-b border-line pr-2 pl-3">
        <span className="text-[11px] font-semibold tracking-wider text-ink-3 uppercase">{t("Transfers")}</span>
        <span className="flex-1" />
        {finished && (
          <button type="button" onClick={clearFinished} title={t("Remove everything that is finished from the list")} className="flex items-center gap-1 rounded-sx-m px-2 py-1 text-xs text-ink-2 hover:bg-hover hover:text-ink">
            <Check size={13} aria-hidden />
            {t("Clear finished")}
          </button>
        )}
        <button type="button" onClick={onToggle} title={t("Fold transfers")} aria-label={t("Fold transfers")} className="rounded-sx-m p-1.5 text-ink-2 hover:bg-hover hover:text-ink">
          <PanelRightClose size={16} aria-hidden />
        </button>
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto">
        {state.opened.length > 0 && (
          <ul>
            {state.opened.map((f) => (
              <li key={f.key} className="border-b border-line bg-panel px-3 py-2">
                <p className="text-sm text-ink">{t("“{name}” changed – upload?", { name: f.name })}</p>
                <p className="text-xs text-ink-3">{sourceName(f.source)}</p>
                <div className="mt-1.5 flex gap-2">
                  <button type="button" onClick={() => dismissOpened(f.key, true)} className="flex items-center gap-1 rounded-sx-m bg-accent-fill px-2 py-1 text-xs text-on-accent">
                    <Upload size={12} aria-hidden />
                    {t("Upload")}
                  </button>
                  <button type="button" onClick={() => dismissOpened(f.key, false)} className="rounded-sx-m px-2 py-1 text-xs text-ink-3 hover:text-ink">
                    {t("Keep only here")}
                  </button>
                </div>
              </li>
            ))}
          </ul>
        )}
        {state.jobs.length === 0 && state.opened.length === 0 ? (
          <div className="p-3">
            <p className="text-sm text-ink-2">{t("No transfers")}</p>
            <p className="mt-1 text-xs leading-relaxed text-ink-3">{t("Drag files onto another pane or onto a source to copy them.")}</p>
          </div>
        ) : (
          <ul>
            {[...state.jobs].reverse().map((job) => (
              <JobRow key={job.id} job={job} />
            ))}
          </ul>
        )}
      </div>
      <StatusLine jobs={state.jobs} busy={busy} />
    </aside>
  );
}
