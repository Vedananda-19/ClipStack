import { useEffect, useState, type ReactNode } from "react";
import { bytes } from "../lib/format";
import { ipc } from "../lib/ipc";
import type { Settings, Stats } from "../lib/types";
import { attempt, saveSettings, toast, useStore } from "../store";
import { HotkeyInput } from "./HotkeyInput";
import { SyncSettings } from "./SyncSettings";
import { Button, Confirm, cx, Input, Select, Switch } from "./ui";

const SECTIONS = ["General", "Shortcuts", "Privacy", "Storage", "Sync"] as const;
type Section = (typeof SECTIONS)[number];

export function Setting({ title, hint, error, children }: { title: string; hint?: ReactNode; error?: string | null; children: ReactNode }) {
  return (
    <div className="flex min-h-14 items-center justify-between gap-6 border-b border-line py-2.5">
      <div className="min-w-0"><p className="font-medium">{title}</p>{error ? <p className="text-xs text-danger">{error}</p> : hint && <p className="max-w-md text-xs text-soft">{hint}</p>}</div>
      <div className="shrink-0">{children}</div>
    </div>
  );
}

export function Toggle({ name, title, hint, disabled }: { name: keyof Settings; title: string; hint?: ReactNode; disabled?: boolean }) {
  const value = useStore((s) => s.settings[name]) as boolean;
  return <Setting title={title} hint={hint}><Switch label={title} checked={value} disabled={disabled} onChange={(v) => void saveSettings({ [name]: v })} /></Setting>;
}

function NumberSetting({ name, title, hint, unit }: { name: "maxTextKb" | "maxImageMb" | "maxEntries"; title: string; hint?: string; unit: string }) {
  const value = useStore((s) => s.settings[name]);
  const [draft, setDraft] = useState(String(value));
  useEffect(() => setDraft(String(value)), [value]);
  const commit = () => { const n = Math.round(Number(draft)); if (n > 0 && n !== value) void saveSettings({ [name]: n }).then(() => setDraft(String(useStore.getState().settings[name]))); else setDraft(String(value)); };
  return <Setting title={title} hint={hint}><span className="flex items-center gap-2"><Input type="number" min={1} aria-label={title} className="w-24 text-right" value={draft} onChange={(e) => setDraft(e.target.value)} onBlur={commit} onKeyDown={(e) => e.key === "Enter" && commit()} /><span className="w-12 text-soft">{unit}</span></span></Setting>;
}

export function SettingsView() {
  const [section, setSection] = useState<Section>("General");
  const Current = { General, Shortcuts, Privacy, Storage, Sync: SyncSettings }[section];
  return (
    <div className="flex h-full flex-col">
      <div role="tablist" aria-label="Settings" className="flex shrink-0 gap-1 border-b border-line px-5 pt-3">
        {SECTIONS.map((s) => <button key={s} type="button" role="tab" aria-selected={s === section} onClick={() => setSection(s)} className={cx("-mb-px border-b-[3px] px-3 py-2 font-medium", s === section ? "border-mark" : "border-transparent text-soft hover:text-ink")}>{s}</button>)}
      </div>
      <div role="tabpanel" className="min-h-0 flex-1 overflow-y-auto"><div className="mx-auto max-w-2xl px-6 py-4"><Current /></div></div>
    </div>
  );
}

function General() {
  const theme = useStore((s) => s.settings.theme);
  return (
    <>
      <Setting title="Theme"><Select aria-label="Theme" value={theme} onChange={(e) => void saveSettings({ theme: e.target.value as Settings["theme"] })}><option value="system">Match system</option><option value="light">Light</option><option value="dark">Dark</option></Select></Setting>
      <Toggle name="launchAtLogin" title="Start when I sign in" hint="Starts in the background, so nothing you copy is missed." />
      <Toggle name="autoPaste" title="Paste after choosing" hint="In quick search, Enter also pastes into the app you were using. Otherwise it only copies, and Ctrl+Enter pastes." />
      <Toggle name="textExpansion" title="Expand snippet triggers as I type" hint="Watches what you type in all apps for your triggers. Only the last 40 characters are held, in memory. Nothing typed is saved or sent." />
      <Toggle name="paused" title="Pause capture" hint="Nothing you copy is recorded while this is on." />
    </>
  );
}

function Shortcuts() {
  const { settings, hotkeys } = useStore();
  const rows = [["hotkeyHistory", "history", "Open history"], ["hotkeyQuick", "quick", "Quick search"], ["hotkeySnippets", "snippets", "Search snippets"]] as const;
  const inApp = [["Arrow keys", "Move"], ["Enter", "Copy"], ["Shift + Enter", "Copy as plain text"], ["Ctrl + Enter", "Copy and paste (quick search)"], ["Ctrl + O", "Open details"], ["Ctrl + P", "Pin or unpin"], ["Delete", "Delete"], ["Ctrl or Shift + click", "Select several"], ["Esc", "Clear or close"]];
  return (
    <>
      <p className="py-2 text-soft">These work in every app. Click one, then press the new keys.</p>
      {rows.map(([name, action, title]) => <Setting key={name} title={title} error={hotkeys.find((h) => h.action === action)?.error}><HotkeyInput label={title} value={settings[name]} onChange={(v) => void saveSettings({ [name]: v })} /></Setting>)}
      <h3 className="pt-6 pb-2 font-semibold">Inside ClipStack</h3>
      <dl className="grid grid-cols-[auto_1fr] gap-x-6 gap-y-1.5">{inApp.map(([k, v]) => <div key={k} className="contents"><dt className="text-soft">{k}</dt><dd>{v}</dd></div>)}</dl>
    </>
  );
}

function Privacy() {
  const settings = useStore((s) => s.settings);
  const [apps, setApps] = useState(settings.excludedApps.join("\n"));
  const [inFile, setInFile] = useState(false);
  useEffect(() => { void ipc.keyInFile().then(setInFile); }, []);
  return (
    <>
      {inFile && <p className="mb-2 rounded-md bg-marked px-3 py-2">This system has no usable keychain, so the key that protects secrets is kept in a file in your user folder.</p>}
      <Setting title="Passwords, keys and tokens" hint="Detected secrets never sync, whichever you choose.">
        <Select aria-label="Passwords, keys and tokens" value={settings.sensitiveMode} onChange={(e) => void saveSettings({ sensitiveMode: e.target.value as Settings["sensitiveMode"] })}><option value="local">Keep, encrypted</option><option value="exclude">Never record</option></Select>
      </Setting>
      <Setting title="Delete secrets after" hint="Pin a secret to keep it.">
        <Select aria-label="Delete secrets after" disabled={settings.sensitiveMode === "exclude"} value={settings.sensitiveExpireMinutes} onChange={(e) => void saveSettings({ sensitiveExpireMinutes: +e.target.value })}>
          {[[5, "5 minutes"], [15, "15 minutes"], [60, "1 hour"], [480, "8 hours"], [1440, "1 day"], [10080, "1 week"], [0, "Never"]].map(([v, l]) => <option key={v} value={v}>{l}</option>)}
        </Select>
      </Setting>
      <Toggle name="detectPasswords" title="Detect possible passwords" hint="Treats short text that looks like a strong password as a secret. This can be wrong. Known key formats are always detected." />
      <div className="grid gap-1.5 py-3">
        <label htmlFor="apps" className="font-medium">Never record these apps</label>
        <p className="text-xs text-soft">One name per line, as shown in history or as the program file name. Apps that mark their content private, as most password managers do, are always skipped.</p>
        <textarea id="apps" rows={5} spellCheck={false} value={apps} onChange={(e) => setApps(e.target.value)} onBlur={() => void saveSettings({ excludedApps: apps.split("\n") })} className="rounded-md border border-line bg-canvas p-2.5" />
      </div>
    </>
  );
}

function Storage() {
  const { settings, revision } = useStore();
  const [stats, setStats] = useState<Stats | null>(null);
  const [asking, setAsking] = useState(false);
  useEffect(() => { void ipc.stats().then(setStats); }, [revision]);
  return (
    <>
      <Setting title="In use" hint={stats ? `${stats.total.toLocaleString()} entries, ${stats.pinned.toLocaleString()} pinned` : " "}><span className="tabular-nums">{stats && `${bytes(stats.databaseBytes)} history, ${bytes(stats.imageBytes)} images`}</span></Setting>
      <NumberSetting name="maxEntries" title="Entries to keep" unit="entries" hint="The oldest are deleted first. Pinned entries and entries in collections always stay." />
      <Setting title="Delete entries older than"><Select aria-label="Delete entries older than" value={settings.maxAgeDays} onChange={(e) => void saveSettings({ maxAgeDays: +e.target.value })}>{[[0, "Never"], [7, "1 week"], [30, "1 month"], [90, "3 months"], [365, "1 year"]].map(([v, l]) => <option key={v} value={v}>{l}</option>)}</Select></Setting>
      <NumberSetting name="maxTextKb" title="Largest text" unit="KB" hint="Longer text is not recorded." />
      <Toggle name="captureImages" title="Record images" />
      <NumberSetting name="maxImageMb" title="Largest image" unit="MB" hint="Size after compression as PNG." />
      <Toggle name="captureFiles" title="Record copied files" hint="Keeps the location of the files, not a copy of them." />
      <Setting title="Clear history" hint="Keeps pinned entries and entries in collections."><Button variant="danger" onClick={() => setAsking(true)}>Clear history</Button></Setting>
      {asking && <Confirm title="Clear history?" body="All entries that are not pinned or in a collection will be deleted. Synced entries are deleted on your other devices too. This cannot be undone." action="Clear history" onClose={() => setAsking(false)} onConfirm={() => void attempt(async () => { const n = await ipc.clear(); toast(`Deleted ${n.toLocaleString()} ${n === 1 ? "entry" : "entries"}`); })} />}
    </>
  );
}
