import { listen } from "@tauri-apps/api/event";
import { create } from "zustand";
import { ipc } from "./lib/ipc";
import type { Collection, HotkeyStatus, Settings, Snippet, SyncStatus } from "./lib/types";

export type View = { name: "history" | "pinned" | "snippets" | "settings" } | { name: "collection"; id: string };
export interface Toast { id: number; text: string; error?: boolean; undo?: () => void }

interface State {
  view: View;
  settings: Settings;
  collections: Collection[];
  snippets: Snippet[];
  sync: SyncStatus;
  hotkeys: HotkeyStatus[];
  toasts: Toast[];
  /** Goes up whenever stored history changes. */
  revision: number;
  /** Deleted in the interface, but still possible to undo. */
  removing: ReadonlySet<string>;
}

export const useStore = create<State>(() => ({
  view: { name: "history" },
  settings: {} as Settings,
  collections: [], snippets: [], hotkeys: [], toasts: [], revision: 0, removing: new Set(),
  sync: { state: "signedOut", message: null, email: null, server: null, pending: 0, lastSync: null },
}));
const set = useStore.setState;

export const go = (view: View) => set({ view });

let toastId = 0;
export function toast(text: string, o: { error?: boolean; undo?: () => void; ms?: number } = {}) {
  const id = ++toastId;
  set((s) => ({ toasts: [...s.toasts.slice(-2), { id, text, error: o.error, undo: o.undo }] }));
  setTimeout(() => dismiss(id), o.ms ?? (o.error ? 7000 : 2200));
  return id;
}
export const dismiss = (id: number) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) }));

/** Runs an action, and shows a message if it fails. Returns whether it worked. */
export async function attempt(action: () => Promise<unknown>, done?: string) {
  try { await action(); if (done) toast(done); return true; }
  catch (e) { toast(String(e instanceof Error ? e.message : e), { error: true }); return false; }
}

export const saveSettings = (change: Partial<Settings>) =>
  attempt(async () => set({ settings: await ipc.saveSettings({ ...useStore.getState().settings, ...change }) }));

const UNDO_MS = 6000;
const waiting = new Map<string[], number>();
function finishRemoval(ids: string[]) {
  clearTimeout(waiting.get(ids));
  if (!waiting.delete(ids)) return;
  void attempt(() => ipc.remove(ids)).then(() => unhide(ids));
}
const unhide = (ids: string[]) => set((s) => ({ removing: new Set([...s.removing].filter((i) => !ids.includes(i))) }));

/** Hides entries at once and deletes them after a few seconds, unless undone. */
export function removeEntries(ids: string[]) {
  if (!ids.length) return;
  set((s) => ({ removing: new Set([...s.removing, ...ids]) }));
  const id = toast(ids.length === 1 ? "Deleted" : `Deleted ${ids.length} entries`, {
    ms: UNDO_MS,
    undo: () => { clearTimeout(waiting.get(ids)); waiting.delete(ids); unhide(ids); dismiss(id); },
  });
  waiting.set(ids, window.setTimeout(() => finishRemoval(ids), UNDO_MS));
}
addEventListener("pagehide", () => [...waiting.keys()].forEach(finishRemoval));

function applyTheme() {
  const choice = useStore.getState().settings.theme;
  const dark = choice === "dark" || (choice !== "light" && matchMedia("(prefers-color-scheme: dark)").matches);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
}

const loadLibrary = async () => { const [snippets, collections] = await Promise.all([ipc.snippets(), ipc.collections()]); set({ snippets, collections }); };

export async function boot() {
  await Promise.all([
    listen("history-changed", () => { set((s) => ({ revision: s.revision + 1 })); void ipc.collections().then((collections) => set({ collections })); }),
    listen("library-changed", () => void loadLibrary()),
    listen<Settings>("settings-changed", (e) => { set({ settings: e.payload }); applyTheme(); }),
    listen<SyncStatus>("sync-status", (e) => set({ sync: e.payload })),
    listen<HotkeyStatus[]>("hotkeys-changed", (e) => set({ hotkeys: e.payload })),
    listen<string>("navigate", (e) => {
      const [name, id] = e.payload.split(":");
      go(name === "collection" && id ? { name, id } : { name: name as "history" });
      dispatchEvent(new Event("focus-search"));
    }),
  ]);
  const [settings, sync, hotkeys] = await Promise.all([ipc.settings(), ipc.syncStatus(), ipc.hotkeys(), loadLibrary()]);
  set({ settings, sync, hotkeys });
  applyTheme();
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", applyTheme);
}
