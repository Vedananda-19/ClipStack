import { Cloud, Pin, Trash2 } from "lucide-react";
import { memo, type MouseEvent } from "react";
import { isMono, kindLabel, sizeLabel, time } from "../lib/format";
import { imageUrl } from "../lib/ipc";
import type { Collection, Entry } from "../lib/types";
import { CollectionIcon, kindIcon, secretIcon } from "./icons";
import { cx, IconButton } from "./ui";

export const ROW_HEIGHT = 62;

function Lead({ e }: { e: Entry }) {
  if (e.kind === "image" && e.blobHash) return <img src={imageUrl(e, "thumb")} alt="" draggable={false} className="checker size-10 shrink-0 rounded-md border border-line object-cover" />;
  if (e.kind === "color") return <span className="size-10 shrink-0 rounded-md border border-line" style={{ background: e.preview }} />;
  const Icon = e.sensitive ? secretIcon : kindIcon[e.kind];
  return <span className="grid size-10 shrink-0 place-items-center rounded-md bg-ink/6 text-soft"><Icon size={17} strokeWidth={1.75} /></span>;
}

interface Props {
  entry: Entry; active: boolean; selected: boolean; copied: boolean; collection?: Collection;
  onClick: (e: MouseEvent, entry: Entry) => void; onOpen: (entry: Entry) => void; onPin: (entry: Entry) => void; onDelete: (entry: Entry) => void;
}

export const EntryRow = memo(function EntryRow({ entry: e, active, selected, copied, collection, onClick, onOpen, onPin, onDelete }: Props) {
  const lines = e.preview.split("\n");
  return (
    <div
      id={`entry-${e.id}`} role="option" aria-selected={active || selected}
      onClick={(ev) => onClick(ev, e)} onDoubleClick={() => onOpen(e)}
      style={{ height: ROW_HEIGHT }}
      className={cx("group relative flex items-center gap-3 border-b border-line/60 pr-3 pl-4", selected ? "bg-marked" : active ? "bg-hover" : "hover:bg-hover")}
    >
      {active && <span className="absolute inset-y-0 left-0 w-1 bg-mark" />}
      <Lead e={e} />
      <div className="min-w-0 flex-1">
        <p className={cx("truncate", isMono(e.kind) && !e.sensitive ? "font-mono text-[12.5px]" : "text-[13.5px]")}>
          {lines[0] || " "}
          {lines.length > 1 && <span className="text-soft"> {lines.slice(1).join(" ").trim()}</span>}
        </p>
        <p className="mt-0.5 flex items-center gap-1.5 truncate text-xs text-soft">
          {copied ? <span className="font-semibold text-ok">Copied</span> : <span>{e.sensitive ? "Secret" : e.kind === "code" && e.meta.language ? e.meta.language : kindLabel[e.kind]}</span>}
          {e.sourceApp && <><Dot /><span className="truncate">{e.sourceApp}</span></>}
          <Dot /><span className="shrink-0">{sizeLabel(e)}</span>
          {collection && <><Dot /><CollectionIcon icon={collection.icon} color={collection.color} size={12} /><span className="truncate">{collection.name}</span></>}
        </p>
      </div>
      <div className="flex shrink-0 items-center" onClick={(ev) => ev.stopPropagation()} onDoubleClick={(ev) => ev.stopPropagation()}>
        <span className="flex items-center gap-1.5 text-xs text-soft tabular-nums group-hover:hidden">
          {e.synced && <Cloud size={12} aria-label="Synced" />}
          {e.pinned && <Pin size={13} fill="var(--mark)" className="text-ink" aria-label="Pinned" />}
          {time(e.capturedAt)}
        </span>
        <span className="hidden group-hover:flex">
          <IconButton tabIndex={-1} icon={Pin} label={e.pinned ? "Unpin" : "Pin"} active={e.pinned} onClick={() => onPin(e)} />
          <IconButton tabIndex={-1} icon={Trash2} label="Delete" onClick={() => onDelete(e)} />
        </span>
      </div>
    </div>
  );
});

const Dot = () => <span aria-hidden className="size-[3px] shrink-0 rounded-full bg-soft/60" />;
