import type { Dot as DotKind } from "../state/sources";

/** The status of a source as a dot: colour says what (docs/gestaltung.md, rule 2). */
export function Dot({ kind, title }: { kind: DotKind; title?: string }) {
  const look: Record<DotKind, string> = {
    ok: "bg-ok",
    busy: "bg-info animate-pulse",
    needs: "bg-warn",
    error: "bg-danger",
    off: "border border-ok bg-transparent",
    unknown: "border border-ink-3 bg-transparent",
  };
  return <span title={title} aria-label={title} className={`inline-block h-2 w-2 shrink-0 rounded-full ${look[kind]}`} />;
}
