import { ClipboardList, Cloud, CloudOff, FolderInput, Pin, PinOff, Search, SearchX, Trash2, X } from "lucide-react";
import { useCallback, useDeferredValue, useEffect, useMemo, useRef, useState } from "react";
import { kindLabel } from "../lib/format";
import { ipc } from "../lib/ipc";
import { parseQuery } from "../lib/query";
import { KINDS, type Entry, type Kind, type Query } from "../lib/types";
import { useEntries } from "../lib/useEntries";
import { attempt, removeEntries, useStore, type View } from "../store";
import { useEntryList } from "./EntryList";
import { Preview } from "./Preview";
import { TransformDialog } from "./TransformDialog";
import { Button, Dialog, Empty, IconButton, Keys, Select } from "./ui";

const DATES = { "": "Any time", today: "Today", yesterday: "Yesterday", week: "Last 7 days", month: "Last 30 days" };
const daysAgo = (n: number) => { const d = new Date(); return new Date(d.getFullYear(), d.getMonth(), d.getDate() - n).getTime(); };

export function HistoryView({ view }: { view: View }) {
  const { collections, settings, sync, revision } = useStore();
  const [text, setText] = useState("");
  const [kind, setKind] = useState("");
  const [app, setApp] = useState("");
  const [date, setDate] = useState<keyof typeof DATES>("");
  const [apps, setApps] = useState<string[]>([]);
  const [open, setOpen] = useState<Entry | null>(null);
  const [transform, setTransform] = useState<string | null>(null);
  const search = useRef<HTMLInputElement>(null);
  const deferred = useDeferredValue(text);

  const query = useMemo<Query>(() => {
    const q = parseQuery(deferred, collections);
    if (kind) q.kinds = [kind as Kind];
    if (app) q.app = app;
    if (date === "yesterday") { q.after = daysAgo(1); q.before = daysAgo(0); }
    else if (date) q.after = daysAgo({ today: 0, week: 6, month: 29 }[date]);
    if (view.name === "pinned") q.pinned = true;
    if (view.name === "collection") q.collectionId = view.id;
    return q;
  }, [deferred, kind, app, date, view, collections]);
  const { entries, total, ready, more } = useEntries(query);

  useEffect(() => { void ipc.stats().then((s) => setApps(s.apps.map((a) => a[0]))); }, [revision]);
  useEffect(() => {
    const focus = () => { search.current?.focus(); search.current?.select(); };
    focus();
    addEventListener("focus-search", focus);
    return () => removeEventListener("focus-search", focus);
  }, []);

  const onOpen = useCallback((e: Entry) => setOpen(e), []);
  const onEnter = useCallback((e: Entry, how: { plain: boolean }) => void attempt(() => ipc.copy(e.id, { plain: how.plain })), []);
  const filtered = !!(text || kind || app || date);
  const reset = () => { setText(""); setKind(""); setApp(""); setDate(""); search.current?.focus(); };

  const empty = !ready ? null : filtered ? (
    <Empty icon={SearchX} title="Nothing matches"><p className="mb-3">Try fewer words, or remove a filter.</p><Button onClick={reset}>Clear search</Button></Empty>
  ) : view.name === "pinned" ? <Empty icon={Pin} title="No pinned entries">Pin anything you reuse often. Pinned entries are never cleaned up.</Empty>
    : view.name === "collection" ? <Empty icon={FolderInput} title="This collection is empty">Select an entry in History, then choose this collection in its details.</Empty>
      : <Empty icon={ClipboardList} title="Copy something to begin"><p>Everything you copy appears here.</p>{settings.hotkeyQuick && <p className="mt-3 flex items-center justify-center gap-2">Search from any app: <Keys hotkey={settings.hotkeyQuick} /></p>}</Empty>;
  const list = useEntryList({ entries, more, resetKey: JSON.stringify(query), empty, onOpen, onEnter, multi: true });

  const chosen = entries.filter((e) => list.selected.has(e.id));
  const ids = [...list.selected];
  const allPinned = chosen.length > 0 && chosen.every((e) => e.pinned);
  const allSynced = chosen.length > 0 && chosen.every((e) => e.synced);
  // Keep the open dialog up to date after pinning or moving the entry.
  const opened = open && (entries.find((e) => e.id === open.id) ?? open);

  return (
    <div className="flex h-full min-w-0" onKeyDown={(e) => { list.onKeyDown(e); if (!e.isPropagationStopped() && e.key === "Escape" && filtered) reset(); }}>
      <div className="flex min-w-0 flex-1 flex-col">
        <div className="shrink-0 border-b border-line px-4 pt-3 pb-2.5">
          <div className="relative">
            <Search size={16} className="absolute top-1/2 left-3 -translate-y-1/2 text-soft" />
            <input ref={search} value={text} onChange={(e) => setText(e.target.value)} spellCheck={false} aria-label="Search history"
              placeholder="Search everything you copied" title="You can also type filters: type:code  app:chrome  in:projects  is:pinned  on:yesterday"
              className="h-10 w-full rounded-lg border border-line bg-canvas pr-9 pl-9 text-sm placeholder:text-soft" />
            {text && <IconButton icon={X} label="Clear text" className="absolute top-1.5 right-1.5" onClick={() => { setText(""); search.current?.focus(); }} />}
          </div>
          <div className="mt-2 flex items-center gap-2 text-xs">
            <Select aria-label="Type" className="h-7" value={kind} onChange={(e) => setKind(e.target.value)}><option value="">All types</option>{KINDS.map((k) => <option key={k} value={k}>{kindLabel[k]}</option>)}</Select>
            <Select aria-label="App" className="h-7 max-w-36" value={app} onChange={(e) => setApp(e.target.value)}><option value="">All apps</option>{apps.map((a) => <option key={a}>{a}</option>)}</Select>
            <Select aria-label="Date" className="h-7" value={date} onChange={(e) => setDate(e.target.value as keyof typeof DATES)}>{Object.entries(DATES).map(([v, l]) => <option key={v} value={v}>{l}</option>)}</Select>
            <span className="ml-auto shrink-0 text-soft tabular-nums">{total.toLocaleString()} {total === 1 ? "entry" : "entries"}</span>
          </div>
        </div>
        {ids.length > 0 && (
          <div role="toolbar" aria-label="Selected entries" className="flex shrink-0 animate-fade items-center gap-1 border-b border-line bg-marked px-4 py-1.5">
            <span className="mr-auto font-medium">{ids.length} selected</span>
            <IconButton icon={allPinned ? PinOff : Pin} label={allPinned ? "Unpin" : "Pin"} onClick={() => void attempt(() => ipc.pin(ids, !allPinned))} />
            {sync.state !== "signedOut" && <IconButton icon={allSynced ? CloudOff : Cloud} label={allSynced ? "Keep only on this device" : "Sync to all devices"} onClick={() => void attempt(() => ipc.setSynced(ids, !allSynced)).then(list.clear)} />}
            <Select aria-label="Add to collection" className="h-7 text-xs" value="-" onChange={(e) => void attempt(() => ipc.collect(ids, e.target.value || null), "Moved").then(list.clear)}>
              <option value="-" disabled>Add to collection</option>{collections.map((c) => <option key={c.id} value={c.id}>{c.name}</option>)}<option value="">Remove from collection</option>
            </Select>
            <IconButton icon={Trash2} label="Delete selected" onClick={() => { removeEntries(ids); list.clear(); }} />
            <IconButton icon={X} label="Clear selection" onClick={list.clear} />
          </div>
        )}
        {list.element}
      </div>
      <aside className="hidden w-[min(400px,38%)] shrink-0 border-l border-line lg:block">
        {list.active && <Preview entry={list.active} onExpand={() => setOpen(list.active)} onTransform={setTransform} />}
      </aside>
      {opened && !transform && <Dialog title="Details" wide onClose={() => setOpen(null)}><Preview entry={opened} large onTransform={setTransform} onDeleted={() => setOpen(null)} /></Dialog>}
      {transform !== null && <TransformDialog text={transform} onClose={() => setTransform(null)} />}
    </div>
  );
}
