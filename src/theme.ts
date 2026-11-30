// Colour theme and style from the be spex kit (docs/gestaltung.md): the same choice as in every be spex
// app, kept by QuaiDeck in its settings. localStorage holds what was last put on the page, so that the
// next start is right from the first picture (public/theme-early.js).

import { useEffect, useState } from "react";
import { apply, normalize, type Appearance, type Axis } from "@bespex/themes";
import { setSetting, settings } from "./backend";

/** The default: follow the system's light or dark, calm style (docs/einrichtung.md, "Aussehen"). */
export const DEFAULT_APPEARANCE: Appearance = normalize({ theme: "auto", style: "calm" });

/** The style axes that change something in QuaiDeck; the picker offers only these. */
export const AXES_USED: Axis[] = ["shape", "structure", "density", "chrome", "effects"];

const CACHE = "quaideck.theme";

let appearance = DEFAULT_APPEARANCE;
const listeners = new Set<() => void>();

function put() {
  const root = document.documentElement;
  apply(appearance, root);
  const attrs = Object.fromEntries([...root.attributes].filter((a) => a.name.startsWith("data-sx-")).map((a) => [a.name, a.value]));
  try {
    localStorage.setItem(CACHE, JSON.stringify(attrs));
  } catch {
    // Without storage only the first picture of the next start is off
  }
  listeners.forEach((l) => l());
}

export function setAppearance(value: Appearance) {
  appearance = normalize(value);
  put();
  void setSetting("appearance", appearance);
}

export function useAppearance(): Appearance {
  const [, redraw] = useState(0);
  useEffect(() => {
    const listener = () => redraw((n) => n + 1);
    listeners.add(listener);
    return () => void listeners.delete(listener);
  }, []);
  return appearance;
}

if (typeof window !== "undefined") {
  void settings()
    .then((s) => {
      appearance = s.appearance ? normalize(s.appearance) : DEFAULT_APPEARANCE;
      put();
    })
    .catch(() => put());
}
