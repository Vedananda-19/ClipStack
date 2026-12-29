import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import type { Collection, Device, Entry, EntryDetail, HotkeyStatus, Page, Query, Settings, Snippet, Stats, SyncStatus } from "./types";

export const ipc = {
  list: (query: Query) => invoke<Page>("list_entries", { query }),
  count: (query: Query) => invoke<number>("count_entries", { query }),
  get: (id: string, reveal = false) => invoke<EntryDetail>("get_entry", { id, reveal }),
  stats: () => invoke<Stats>("stats"),
  copy: (id: string, o: { plain?: boolean; paste?: boolean; fromPalette?: boolean } = {}) =>
    invoke<void>("copy_entry", { id, plain: !!o.plain, paste: !!o.paste, fromPalette: !!o.fromPalette }),
  copyText: (content: string) => invoke<void>("copy_text", { content }),
  remove: (ids: string[]) => invoke<void>("delete_entries", { ids }),
  pin: (ids: string[], pinned: boolean) => invoke<void>("pin_entries", { ids, pinned }),
  collect: (ids: string[], collectionId: string | null) => invoke<void>("collect_entries", { ids, collectionId }),
  setSynced: (ids: string[], sync: boolean) => invoke<number>("sync_entries", { ids, sync }),
  clear: () => invoke<number>("clear_history"),
  snippets: () => invoke<Snippet[]>("list_snippets"),
  saveSnippet: (snippet: Snippet) => invoke<Snippet>("save_snippet", { snippet }),
  deleteSnippet: (id: string) => invoke<void>("delete_snippet", { id }),
  copySnippet: (id: string, paste = false, fromPalette = false) => invoke<void>("copy_snippet", { id, paste, fromPalette }),
  collections: () => invoke<Collection[]>("list_collections"),
  saveCollection: (collection: Collection) => invoke<Collection>("save_collection", { collection }),
  deleteCollection: (id: string) => invoke<void>("delete_collection", { id }),
  settings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) => invoke<Settings>("save_settings", { settings }),
  hotkeys: () => invoke<HotkeyStatus[]>("hotkey_status"),
  suspendHotkeys: (suspend: boolean) => invoke<void>("suspend_hotkeys", { suspend }),
  keyInFile: () => invoke<boolean>("key_in_file"),
  syncStatus: () => invoke<SyncStatus>("sync_status"),
  syncNow: () => invoke<void>("sync_now"),
  signIn: (server: string, email: string, password: string, create: boolean) => invoke<void>("sync_sign_in", { server, email, password, create }),
  signOut: () => invoke<void>("sync_sign_out"),
  deleteAccount: () => invoke<void>("sync_delete_account"),
  changePassword: (current: string, next: string) => invoke<void>("sync_change_password", { current, new: next }),
  devices: () => invoke<Device[]>("sync_devices"),
  revokeDevice: (id: string) => invoke<void>("sync_revoke", { id }),
  syncExisting: () => invoke<number>("sync_existing"),
  hideQuick: () => invoke<void>("hide_quick"),
  showMain: (view: string | null = null) => invoke<void>("show_main", { view }),
  openLink: (url: string) => invoke<void>("open_link", { url }),
  revealFile: (path: string) => invoke<void>("reveal_file", { path }),
};

export function imageUrl(e: Pick<Entry, "blobHash">, size: "thumb" | "image") {
  // convertFileSrc escapes slashes, so build the path by hand from the scheme's origin.
  return convertFileSrc("", "clip") + `${size}/${e.blobHash}`;
}
