// Questions of the core waiting for the user: one dialog at a time, in order.

import * as be from "../backend";
import type { AnswerOut, AskRequest } from "../backend";
import { store } from "./store";

export const asksStore = store<AskRequest[]>([]);

let started = false;
export function startAsks() {
  if (started) return;
  started = true;
  void be.onAsk((r) => asksStore.set((q) => [...q, r]));
}

export function reply(id: number, a: AnswerOut) {
  asksStore.set((q) => q.filter((r) => r.id !== id));
  void be.answer(id, a);
}
