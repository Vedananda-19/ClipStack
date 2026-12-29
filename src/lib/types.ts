export const KINDS = ["text", "rich", "url", "email", "phone", "color", "code", "json", "sql", "command", "image", "files"] as const;
export type Kind = (typeof KINDS)[number];

export interface Meta { language?: string; width?: number; height?: number; lines: number; words: number; chars: number; items: number; hasRich: boolean }
export interface Entry {
  id: string; kind: Kind; preview: string; meta: Meta; size: number; blobHash: string | null; sourceApp: string | null;
  capturedAt: number; createdAt: number; useCount: number; pinned: boolean; collectionId: string | null;
  sensitive: string | null; expiresAt: number | null; synced: boolean;
}
export interface FileRef { path: string; exists: boolean; isDir: boolean; size: number }
export interface EntryDetail extends Entry { content: string | null; html: string | null; files: FileRef[] }
export interface Cursor { capturedAt: number; seq: number }
export interface Query {
  text?: string; kinds?: Kind[]; app?: string | null; collectionId?: string | null; pinned?: boolean;
  after?: number | null; before?: number | null; cursor?: Cursor | null; limit?: number;
}
export interface Page { entries: Entry[]; next: Cursor | null }
export interface Snippet {
  id: string; title: string; content: string; category: string; tags: string[]; favorite: boolean;
  trigger: string; shortcut: string; useCount: number; updatedAt: number; localOnly: boolean;
}
export interface Collection { id: string; name: string; color: string; icon: string; position: number; count: number }
export interface Stats { total: number; pinned: number; databaseBytes: number; imageBytes: number; apps: [string, number][] }
export interface Settings {
  paused: boolean; captureImages: boolean; captureFiles: boolean; maxTextKb: number; maxImageMb: number; excludedApps: string[];
  maxEntries: number; maxAgeDays: number; sensitiveMode: "exclude" | "local"; sensitiveExpireMinutes: number; detectPasswords: boolean;
  hotkeyHistory: string; hotkeyQuick: string; hotkeySnippets: string; theme: "system" | "light" | "dark"; autoPaste: boolean;
  launchAtLogin: boolean; textExpansion: boolean; syncEnabled: boolean; syncText: boolean; syncLinks: boolean; syncCode: boolean;
  syncImages: boolean; syncSnippets: boolean; syncCollections: boolean;
}
export interface HotkeyStatus { action: string; hotkey: string; error: string | null }
export interface SyncStatus {
  state: "signedOut" | "paused" | "idle" | "syncing" | "offline" | "error";
  message: string | null; email: string | null; server: string | null; pending: number; lastSync: number | null;
}
export interface Device { id: string; name: string; platform: string; created_at: number; last_seen_at: number; current: boolean }
