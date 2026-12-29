import { AlertTriangle, Cloud, CloudOff, History, PauseCircle, Pencil, Pin, Plus, RefreshCw, Settings as Gear, StickyNote, type LucideIcon } from "lucide-react";
import { useState, type ReactNode } from "react";
import { ipc } from "../lib/ipc";
import type { Collection } from "../lib/types";
import { attempt, go, saveSettings, useStore, type View } from "../store";
import { CollectionIcon, collectionColors, collectionIcons } from "./icons";
import { describeSync } from "./SyncSettings";
import { Button, cx, Dialog, Field, IconButton, Input } from "./ui";

export function Sidebar() {
  const { view, collections, settings, sync } = useStore();
  const [editing, setEditing] = useState<Collection | null>(null);
  const item = (to: View, label: string, icon: ReactNode, extra?: ReactNode) => {
    const on = view.name === to.name && (to.name !== "collection" || (view.name === "collection" && view.id === to.id));
    return (
      <div key={label + ("id" in to ? to.id : "")} className={cx("group flex h-8 items-center rounded-md pr-1", on ? "bg-ink/10 font-semibold" : "hover:bg-ink/5")}>
        <button type="button" aria-current={on ? "page" : undefined} onClick={() => go(to)} className="flex h-full min-w-0 flex-1 items-center gap-2.5 rounded-md px-2 text-left">{icon}<span className="truncate">{label}</span></button>{extra}
      </div>
    );
  };
  const icon = (I: LucideIcon) => <I size={16} strokeWidth={1.9} className="shrink-0" />;
  const SyncIcon = { signedOut: CloudOff, paused: CloudOff, idle: Cloud, syncing: RefreshCw, offline: CloudOff, error: AlertTriangle }[sync.state];

  return (
    <nav aria-label="Main" className="flex w-52 shrink-0 flex-col border-r border-line bg-side p-2.5">
      <div className="grid gap-0.5">
        {item({ name: "history" }, "History", icon(History))}
        {item({ name: "pinned" }, "Pinned", icon(Pin))}
        {item({ name: "snippets" }, "Snippets", icon(StickyNote))}
      </div>
      <div className="mt-5 flex items-center justify-between pl-2"><h2 className="text-xs font-semibold text-soft">Collections</h2><IconButton icon={Plus} label="New collection" onClick={() => setEditing({ id: "", name: "", color: collectionColors[5]!, icon: "folder", position: 0, count: 0 })} /></div>
      <div className="mt-0.5 grid min-h-0 flex-1 content-start gap-0.5 overflow-y-auto">
        {collections.map((c) => item({ name: "collection", id: c.id }, c.name, <CollectionIcon icon={c.icon} color={c.color} size={16} />, <>
          <span className="px-1.5 text-xs font-normal text-soft tabular-nums group-focus-within:hidden group-hover:hidden">{c.count || ""}</span>
          <IconButton icon={Pencil} label={`Edit ${c.name}`} className="hidden size-6 group-focus-within:grid group-hover:grid" onClick={() => setEditing(c)} />
        </>))}
        {!collections.length && <p className="px-2 text-xs text-soft">Group entries by project, course or topic.</p>}
      </div>
      {settings.paused && <button type="button" onClick={() => void saveSettings({ paused: false })} className="mb-1 flex items-center gap-2 rounded-md bg-mark px-2 py-1.5 text-left font-medium text-[#15181c]"><PauseCircle size={16} /> Paused. Resume</button>}
      <div className="grid gap-0.5 border-t border-line pt-2">
        {sync.state !== "signedOut" && <button type="button" title={sync.message ?? "Sync now"} onClick={() => void ipc.syncNow()} className={cx("flex h-8 items-center gap-2.5 rounded-md px-2 text-left text-xs hover:bg-ink/5", sync.state === "error" ? "text-danger" : "text-soft")}><SyncIcon size={16} className={cx("shrink-0", sync.state === "syncing" && "animate-spin")} /><span className="truncate">{describeSync(sync)}</span></button>}
        {item({ name: "settings" }, "Settings", icon(Gear))}
      </div>
      {editing && <CollectionDialog start={editing} onClose={() => setEditing(null)} />}
    </nav>
  );
}

function CollectionDialog({ start, onClose }: { start: Collection; onClose: () => void }) {
  const [c, setC] = useState(start);
  const save = () => void attempt(() => ipc.saveCollection(c)).then((ok) => ok && onClose());
  const remove = () => void attempt(() => ipc.deleteCollection(c.id), "Collection deleted. Its entries are still in History").then((ok) => { if (ok) { go({ name: "history" }); onClose(); } });
  return (
    <Dialog title={start.id ? "Edit collection" : "New collection"} onClose={onClose}>
      <form className="grid gap-4 p-4" onSubmit={(e) => { e.preventDefault(); save(); }}>
        <Field label="Name"><Input autoFocus required maxLength={60} value={c.name} onChange={(e) => setC({ ...c, name: e.target.value })} /></Field>
        <div role="radiogroup" aria-label="Color" className="flex gap-2">{collectionColors.map((v, i) => <button key={v} type="button" role="radio" aria-label={`Color ${i + 1}`} aria-checked={c.color === v} onClick={() => setC({ ...c, color: v })} className={cx("size-7 rounded-full border-2 border-canvas", c.color === v && "ring-2 ring-ink")} style={{ background: v }} />)}</div>
        <div role="radiogroup" aria-label="Icon" className="flex flex-wrap gap-1">{Object.keys(collectionIcons).map((v) => <button key={v} type="button" role="radio" aria-label={v} aria-checked={c.icon === v} onClick={() => setC({ ...c, icon: v })} className={cx("grid size-9 place-items-center rounded-md", c.icon === v ? "bg-ink/12" : "hover:bg-hover")}><CollectionIcon icon={v} color={c.color} size={18} /></button>)}</div>
        <div className="flex gap-2 pt-1">{start.id && <Button variant="danger" onClick={remove}>Delete collection</Button>}<span className="flex-1" /><Button onClick={onClose}>Cancel</Button><Button type="submit" variant="primary">Save</Button></div>
      </form>
    </Dialog>
  );
}
