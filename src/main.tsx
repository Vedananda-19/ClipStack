import { TriangleAlert } from "lucide-react";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { QuickPalette } from "./components/QuickPalette";
import { Button, Empty } from "./components/ui";
import { boot } from "./store";
import "./styles.css";

const quick = new URLSearchParams(location.search).get("view") === "quick";
// The webview's own menu offers "Reload" and "Back", which mean nothing here.
addEventListener("contextmenu", (e) => { if (!(e.target as HTMLElement).closest("input, textarea, .selectable")) e.preventDefault(); });

const root = createRoot(document.getElementById("root")!);
boot().then(
  () => root.render(<StrictMode>{quick ? <QuickPalette /> : <App />}</StrictMode>),
  (e) => root.render(
    <Empty icon={TriangleAlert} title="ClipStack could not load"><p className="selectable mb-3">{String(e)}</p><Button onClick={() => location.reload()}>Try again</Button></Empty>,
  ),
);
