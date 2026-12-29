import { Copy, Plus, Search, Star, StickyNote, Trash2 } from "lucide-react";
import { useMemo, useState } from "react";
import { ipc } from "../lib/ipc";
import type { Snippet } from "../lib/types";
import { attempt, go, useStore } from "../store";
import { HotkeyInput } from "./HotkeyInput";
import { Button, Confirm, cx, Empty, Field, IconButton, Input, Select, Switch } from "./ui";

const blank: Snippet = { id: "", title: "", content: "", category: "", tags: [], favorite: false, trigger: "", shortcut: "", useCount: 0, updatedAt: 0, localOnly: false };

export function matchSnippets(all: Snippet[], text: string) {
  const words = text.toLowerCase().split(/\s+/).filter(Boolean);
  return all.filter((s) => { const hay = `${s.title} ${s.trigger} ${s.category} ${s.tags.map((t) => "#" + t).join(" ")} ${s.content}`.toLowerCase(); return words.every((w) => hay.includes(w)); });
}

export function SnippetsView() {
  const snippets = useStore((s) => s.snippets);
  const [text, setText] = useState("");
  const [category, setCategory] = useState("");
  const [current, setCurrent] = useState<Snippet | null>(null);
  const categories = useMemo(() => [...new Set(snippets.map((s) => s.category).filter(Boolean))].sort(), [snippets]);
  const shown = matchSnippets(snippets, text).filter((s) => !category || s.category === category);

  return (
    <div className="flex h-full">
      <div className="flex w-[min(340px,42%)] shrink-0 flex-col border-r border-line">
        <div className="grid gap-2 border-b border-line p-3">
          <div className="flex gap-2">
            <div className="relative min-w-0 flex-1"><Search size={14} className="absolute top-1/2 left-2.5 -translate-y-1/2 text-soft" /><Input aria-label="Search snippets" placeholder="Search snippets" className="w-full pl-8" value={text} onChange={(e) => setText(e.target.value)} /></div>
            <Button variant="primary" icon={Plus} onClick={() => setCurrent({ ...blank, category })}>New</Button>
          </div>
          {categories.length > 0 && <Select aria-label="Category" value={category} onChange={(e) => setCategory(e.target.value)}><option value="">All categories</option>{categories.map((c) => <option key={c}>{c}</option>)}</Select>}
        </div>
        <ul className="min-h-0 flex-1 overflow-y-auto">
          {shown.map((s) => (
            <li key={s.id} className={cx("group flex items-center border-b border-line/60 pr-2", current?.id === s.id ? "bg-marked" : "hover:bg-hover")}>
              <button type="button" className="min-w-0 flex-1 px-4 py-2.5 text-left" onClick={() => setCurrent(s)} onDoubleClick={() => void attempt(() => ipc.copySnippet(s.id), "Copied")}>
                <span className="flex items-center gap-1.5"><span className="truncate font-medium">{s.title}</span>{s.favorite && <Star size={12} fill="var(--mark)" className="shrink-0" aria-label="Favorite" />}{s.trigger && <code className="ml-auto shrink-0 rounded bg-ink/8 px-1.5 font-mono text-[11px]">{s.trigger}</code>}</span>
                <span className="block truncate text-xs text-soft">{s.content.replace(/\s+/g, " ").slice(0, 120)}</span>
              </button>
              <IconButton icon={Copy} label="Copy snippet" onClick={() => void attempt(() => ipc.copySnippet(s.id), "Copied")} />
            </li>
          ))}
          {!shown.length && <li className="h-64"><Empty icon={StickyNote} title={snippets.length ? "Nothing matches" : "No snippets yet"}>{!snippets.length && "Save text you use again and again: replies, commands, links."}</Empty></li>}
        </ul>
      </div>
      <div className="min-w-0 flex-1 overflow-y-auto">
        {current ? <Editor key={current.id || "new"} start={current} categories={categories} onDone={setCurrent} /> : <Empty icon={StickyNote} title="Choose a snippet">Select one to edit it, or create a new one.</Empty>}
      </div>
    </div>
  );
}

function Editor({ start, categories, onDone }: { start: Snippet; categories: string[]; onDone: (s: Snippet | null) => void }) {
  const { settings, sync, hotkeys } = useStore();
  const [s, setS] = useState(start);
  const [tags, setTags] = useState(start.tags.join(", "));
  const [asking, setAsking] = useState(false);
  const set = (change: Partial<Snippet>) => setS((old) => ({ ...old, ...change }));
  const live = useStore((st) => st.snippets.find((x) => x.id === s.id));
  const problem = hotkeys.find((h) => h.action === `snippet:${s.id}`)?.error;
  const canSync = sync.state !== "signedOut" && settings.syncSnippets;
  const save = () => void attempt(async () => {
    const saved = await ipc.saveSnippet({ ...s, tags: tags.split(",") });
    setS(saved); setTags(saved.tags.join(", ")); onDone(saved);
  }, "Saved");

  return (
    <form className="mx-auto grid max-w-2xl gap-4 p-5" onSubmit={(e) => { e.preventDefault(); save(); }} onKeyDown={(e) => { if ((e.ctrlKey || e.metaKey) && e.key === "s") { e.preventDefault(); save(); } }}>
      <div className="flex items-end gap-2">
        <div className="flex-1"><Field label="Title"><Input autoFocus={!s.id} value={s.title} placeholder="Taken from the first line if empty" onChange={(e) => set({ title: e.target.value })} /></Field></div>
        <IconButton icon={Star} label={s.favorite ? "Remove from favorites" : "Add to favorites"} active={s.favorite} className="mb-0.5" onClick={() => set({ favorite: !s.favorite })} />
      </div>
      <Field label="Content"><textarea required value={s.content} spellCheck={false} onChange={(e) => set({ content: e.target.value })} className="min-h-52 resize-y rounded-md border border-line bg-canvas p-3 font-mono text-[12.5px] leading-relaxed" /></Field>
      <div className="grid grid-cols-2 gap-4">
        <Field label="Category"><Input list="categories" value={s.category} onChange={(e) => set({ category: e.target.value })} /><datalist id="categories">{categories.map((c) => <option key={c} value={c} />)}</datalist></Field>
        <Field label="Tags" hint="Separate with commas"><Input value={tags} onChange={(e) => setTags(e.target.value)} /></Field>
        <Field label="Trigger" hint={settings.textExpansion ? "Type this in any app to insert the snippet" : <>Text expansion is off. <button type="button" className="underline" onClick={() => go({ name: "settings" })}>Turn it on in Settings</button></>}><Input className="font-mono" placeholder=";sig" value={s.trigger} onChange={(e) => set({ trigger: e.target.value })} /></Field>
        <div className="grid content-start gap-1"><span className="font-medium">Shortcut</span><HotkeyInput label="Snippet shortcut" value={s.shortcut} onChange={(shortcut) => set({ shortcut })} />{problem ? <span className="text-xs text-danger">{problem}</span> : <span className="text-xs text-soft">Pastes the snippet from any app</span>}</div>
      </div>
      {canSync && <div className="flex items-center justify-between gap-4 border-t border-line pt-4"><div><p className="font-medium">Keep only on this device</p><p className="text-xs text-soft">Snippets that contain a password or key are never synced.</p></div><Switch label="Keep only on this device" checked={s.localOnly} onChange={(localOnly) => set({ localOnly })} /></div>}
      <div className="flex items-center gap-2 border-t border-line pt-4">
        <Button variant="primary" type="submit">Save</Button>
        {s.id ? <Button variant="danger" icon={Trash2} onClick={() => setAsking(true)}>Delete</Button> : <Button variant="ghost" onClick={() => onDone(null)}>Cancel</Button>}
        {live && <span className="ml-auto text-xs text-soft">Used {live.useCount} {live.useCount === 1 ? "time" : "times"}</span>}
      </div>
      {asking && <Confirm title="Delete this snippet?" body={<>“{s.title}” will be deleted{s.localOnly ? "" : " from all your devices"}. This cannot be undone.</>} action="Delete snippet" onClose={() => setAsking(false)} onConfirm={() => void attempt(() => ipc.deleteSnippet(s.id), "Deleted").then((ok) => ok && onDone(null))} />}
    </form>
  );
}
