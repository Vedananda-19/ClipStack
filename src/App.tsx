import { HistoryView } from "./components/HistoryView";
import { SettingsView } from "./components/SettingsView";
import { Sidebar } from "./components/Sidebar";
import { SnippetsView } from "./components/SnippetsView";
import { Toasts } from "./components/ui";
import { useStore } from "./store";

export function App() {
  const view = useStore((s) => s.view);
  return (
    <div className="flex h-full" onKeyDown={(e) => { if ((e.ctrlKey || e.metaKey) && e.key === "f") { e.preventDefault(); dispatchEvent(new Event("focus-search")); } }}>
      <Sidebar />
      <main className="min-w-0 flex-1">
        {view.name === "snippets" ? <SnippetsView /> : view.name === "settings" ? <SettingsView /> : <HistoryView key={view.name === "collection" ? view.id : view.name} view={view} />}
      </main>
      <Toasts />
    </div>
  );
}
