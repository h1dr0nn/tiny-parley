import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect } from "react";
import { Add, Drop } from "./Add";
import { setZoom, shortcut, useMenuBar } from "./AppMenu";
import { Corner, WindowButtons } from "./Frame";
import { isPhone } from "./api";
import { New } from "./New";
import { List, usePhone } from "./phone";
import { Recording } from "./Recording";
import { Settings, TEXT_SIZE } from "./Settings";
import { Sidebar } from "./Sidebar";
import { useStore } from "./store";
import { Alert, Notice } from "./ui";
import { Welcome } from "./Welcome";

export function App() {
  const app = useStore((s) => s.app);
  const page = useStore((s) => s.page);
  const narrow = useStore((s) => s.narrow);

  useMenuBar();
  usePhone();

  useEffect(() => {
    const s = useStore.getState();
    void s
      .init()
      .then(() => {
        // a reload of the page finds the recording that is still running
        const [id] = useStore.getState().app?.active ?? [];
        if (id) s.go({ name: "recording", id });
      })
      .finally(() => !isPhone && void getCurrentWindow().show());
    if (isPhone) return;
    setZoom(Number(localStorage.getItem("zoom")) || 1);
    const focus = () => document.documentElement.classList.toggle("unfocused", !document.hasFocus());
    window.addEventListener("focus", focus);
    window.addEventListener("blur", focus);
    const menu = (e: Event) => {
      if (!(e.target as Element).closest("input, textarea")) e.preventDefault();
    };
    // the browser takes any key, even a shortcut, for moving with the keys
    const keys = (on: boolean) => document.documentElement.classList.toggle("keys", on);
    const pointer = () => keys(false);
    const moving = (e: KeyboardEvent) => {
      if (e.key === "Tab" || (e.key.startsWith("Arrow") && !(e.target as Element).closest("input, textarea"))) keys(true);
    };
    const key = (e: KeyboardEvent) => {
      if (shortcut(e)) e.preventDefault();
    };
    window.addEventListener("pointerdown", pointer, true);
    window.addEventListener("keydown", moving, true);
    window.addEventListener("keydown", key);
    window.addEventListener("contextmenu", menu);
    return () => {
      window.removeEventListener("focus", focus);
      window.removeEventListener("blur", focus);
      window.removeEventListener("pointerdown", pointer, true);
      window.removeEventListener("keydown", moving, true);
      window.removeEventListener("keydown", key);
      window.removeEventListener("contextmenu", menu);
    };
  }, []);

  const theme = app?.settings.theme ?? "auto";
  useEffect(() => {
    const q = matchMedia("(prefers-color-scheme: dark)");
    const set = () => {
      document.documentElement.dataset.theme = theme === "auto" ? (q.matches ? "dark" : "light") : theme;
    };
    set();
    q.addEventListener("change", set);
    return () => q.removeEventListener("change", set);
  }, [theme]);
  const size = app?.settings.textSize || TEXT_SIZE;
  useEffect(() => document.documentElement.style.setProperty("--text-size", `${size}px`), [size]);
  useEffect(() => {
    if (app) {
      document.documentElement.lang = app.lang;
      document.documentElement.dataset.os = app.os;
    }
  }, [app]);

  if (!app) return null;
  if (isPhone) {
    return (
      <div className="window">
        <main>
          {page.name === "list" && <List />}
          {page.name === "new" && <New />}
          {page.name === "add" && <Add />}
          {page.name === "recording" && <Recording key={page.id} id={page.id} />}
        </main>
        <Settings />
        <Welcome />
        <Notice />
        <Alert />
      </div>
    );
  }
  return (
    <div className={narrow ? "window narrow" : "window"}>
      <Sidebar />
      <main>
        {page.name === "new" && <New />}
        {page.name === "add" && <Add />}
        {page.name === "recording" && <Recording key={page.id} id={page.id} />}
      </main>
      <Drop />
      <Corner />
      <WindowButtons />
      <Settings />
      <Welcome />
      <Notice />
      <Alert />
    </div>
  );
}
