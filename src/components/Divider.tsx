import { useRef } from "react";
import { t } from "../i18n";

/**
 * A hairline between two zones that shows itself only on hover (docs/gestaltung.md, rule 4). Dragging
 * reports the new width; `side` says on which side of the line the zone lies that changes.
 */
export function Divider({ width, side, onWidth, onReset }: { width: number; side: "left" | "right"; onWidth: (w: number) => void; onReset: () => void }) {
  const start = useRef<{ x: number; width: number } | null>(null);
  return (
    <div
      role="separator"
      aria-orientation="vertical"
      title={t("Drag to resize, double-click for the default width")}
      className="group relative w-px shrink-0 cursor-col-resize bg-line/0 select-none"
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        start.current = { x: e.clientX, width };
      }}
      onPointerMove={(e) => {
        if (!start.current) return;
        const moved = e.clientX - start.current.x;
        onWidth(start.current.width + (side === "left" ? moved : -moved));
      }}
      onPointerUp={() => (start.current = null)}
      onDoubleClick={onReset}
    >
      {/* A wider grip than the line itself */}
      <div className="absolute inset-y-0 -left-[3px] -right-[3px]" />
      <div className="absolute inset-y-0 left-0 w-px bg-line opacity-60 transition-opacity group-hover:bg-accent group-hover:opacity-100" />
    </div>
  );
}
