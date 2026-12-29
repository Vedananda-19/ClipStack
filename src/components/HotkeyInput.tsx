import { X } from "lucide-react";
import { useEffect, useState } from "react";
import { hotkeyFrom } from "../lib/hotkey";
import { ipc } from "../lib/ipc";
import { IconButton, Keys } from "./ui";

export function HotkeyInput({ value, onChange, label }: { value: string; onChange: (v: string) => void; label: string }) {
  const [recording, setRecording] = useState(false);
  useEffect(() => {
    if (!recording) return;
    // Otherwise pressing a shortcut that is already in use would trigger it instead of recording it.
    void ipc.suspendHotkeys(true);
    return () => void ipc.suspendHotkeys(false);
  }, [recording]);
  return (
    <span className="inline-flex items-center gap-1">
      <button type="button" aria-label={`${label}: ${value || "not set"}. Press to change`} onClick={() => setRecording(true)} onBlur={() => setRecording(false)}
        onKeyDown={(e) => {
          if (!recording) return;
          e.preventDefault(); e.stopPropagation();
          if (e.key === "Escape") return setRecording(false);
          const h = hotkeyFrom(e.nativeEvent);
          if (h) { setRecording(false); onChange(h); }
        }}
        className="flex h-8 min-w-40 items-center rounded-md border border-line bg-canvas px-2.5 hover:bg-hover">
        {recording ? <span className="text-soft">Press the keys…</span> : value ? <Keys hotkey={value} /> : <span className="text-soft">Not set</span>}
      </button>
      {value && <IconButton icon={X} label={`Remove ${label}`} onClick={() => onChange("")} />}
    </span>
  );
}
