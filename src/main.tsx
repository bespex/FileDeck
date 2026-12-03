import { StrictMode, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { lang, onLang } from "./i18n";
import "./index.css";
import "./theme";
import { inTauri, mockFileDrop, mockOtherCopy } from "./backend";
import * as deckState from "./state/deck";
import * as targetState from "./state/targets";
import { transfersStore } from "./state/transfers";
import { sourceDragStore, uiStore } from "./state/ui";

// The preview only: the states readable from outside, for tools/shot.mjs `eval:`
if (!inTauri) Object.assign(window, { fd: { deck: deckState, transfers: transfersStore, ui: uiStore, targets: targetState, sourceDrag: sourceDragStore, fileDrop: mockFileDrop, otherCopy: mockOtherCopy } });

// The right mouse button belongs to FileDeck (context menus come with M6), not to the web view's menu
// with Reload and Inspect. Text fields keep theirs; Shift + right click still opens it for developers.
document.addEventListener("contextmenu", (e) => {
  const editable = (e.target as HTMLElement).closest("input, textarea, [contenteditable=true]");
  if (!editable && !e.shiftKey) e.preventDefault();
});

/** The app, drawn anew in a new language. */
function Root() {
  const [current, setCurrent] = useState(lang);
  useEffect(() => onLang(() => setCurrent(lang)), []);
  return <App key={current} />;
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Root />
  </StrictMode>,
);
