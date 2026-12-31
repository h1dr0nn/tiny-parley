import { CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu } from "@tauri-apps/api/menu";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect } from "react";
import { type Theme, api } from "./api";
import type { Text } from "./i18n";
import { type Page, useStore } from "./store";
import { type Item, MenuButton } from "./ui";

type Edit = "undo" | "redo" | "cut" | "copy" | "paste" | "selectAll";

interface Command {
  label: string;
  run: () => void;
  /** With Ctrl on Windows and Command on macOS. Several characters are shown but handled elsewhere. */
  key?: string;
  /** What macOS already has an item for. */
  system?: "Undo" | "Redo" | "Cut" | "Copy" | "Paste" | "SelectAll" | "Minimize" | "Fullscreen" | "CloseWindow" | "Quit";
  checked?: boolean;
  disabled?: boolean;
}
interface Section {
  label: string;
  items: (Command | "line")[];
}

// opening the menu takes the focus away from the text it should act on
let field: HTMLInputElement | HTMLTextAreaElement | null = null;
document.addEventListener("focusin", (e) => {
  const at = e.target as HTMLElement;
  if (at.matches("input, textarea")) field = at as HTMLInputElement;
  else if (!at.closest(".menu, .app-menu")) field = null;
});

async function edit(what: Edit) {
  const text = what === "paste" ? await api.clipboard().catch(() => "") : "";
  if (field?.isConnected) field.focus();
  if (what !== "paste") document.execCommand(what);
  else if (field?.isConnected && text) document.execCommand("insertText", false, text);
}

const zooms = [0.8, 0.9, 1, 1.1, 1.25, 1.5];
let zoom = Number(localStorage.getItem("zoom")) || 1;
export function setZoom(to: number) {
  zoom = to;
  localStorage.setItem("zoom", String(to));
  void getCurrentWebview().setZoom(to);
}
const nextZoom = (d: number) => setZoom(zooms[Math.max(0, Math.min(zooms.length - 1, zooms.indexOf(zoom) + d))] ?? 1);

export const lookForUpdate = () => {
  useStore.setState({ settings: "about" });
  void useStore.getState().checkUpdate();
};

function sections(): Section[] {
  const s = useStore.getState();
  const { t, app, page, filter } = s;
  const go = (p: Page) => () => s.go(p);
  const settings = (tab: "general" | "about") => () => useStore.setState({ settings: tab });
  const w = getCurrentWindow();
  const theme = (v: Theme, label: string): Command => ({ label, checked: app?.settings.theme === v, run: () => void s.save({ theme: v }) });
  const show = (kind: typeof filter, label: string): Command => ({ label, checked: filter === kind, run: () => useStore.setState({ filter: kind, narrow: false }) });
  const change = (what: Edit, label: string, key: string, system: Command["system"]): Command => ({ label, key, system, disabled: what !== "copy" && !field, run: () => void edit(what) });
  return [
    {
      label: t.menuFile,
      items: [
        { label: t.newRecording, key: "N", run: go({ name: "new" }), disabled: page.name === "new" },
        { label: t.addRecording, key: "O", run: go({ name: "add" }), disabled: page.name === "add" },
        { label: t.openRecordings, run: () => void s.run(api.reveal(null)) },
        "line",
        { label: `${t.settings}…`, key: ",", run: settings("general") },
        "line",
        { label: t.quit, system: "Quit", run: () => void w.close() },
      ],
    },
    {
      label: t.menuEdit,
      items: [
        change("undo", t.undo, "Z", "Undo"),
        change("redo", t.redo, "Y", "Redo"),
        "line",
        change("cut", t.cut, "X", "Cut"),
        change("copy", t.copy, "C", "Copy"),
        change("paste", t.paste, "V", "Paste"),
        change("selectAll", t.selectAll, "A", "SelectAll"),
        "line",
        { label: t.search, key: "F", run: find },
      ],
    },
    {
      label: t.menuView,
      items: [
        { label: s.narrow ? t.showSidebar : t.hideSidebar, key: "B", run: () => useStore.setState({ narrow: !s.narrow }) },
        "line",
        theme("auto", t.systemLang),
        theme("light", t.light),
        theme("dark", t.dark),
        "line",
        { label: t.zoomIn, key: "=", run: () => nextZoom(1) },
        { label: t.zoomOut, key: "-", run: () => nextZoom(-1) },
        { label: t.zoomReset, key: "0", run: () => setZoom(1) },
      ],
    },
    {
      label: t.menuGo,
      items: [
        { label: t.back, key: "[", run: () => s.step(-1), disabled: !s.past.length },
        { label: t.forward, key: "]", run: () => s.step(1), disabled: !s.ahead.length },
        "line",
        show(null, t.all),
        show("meeting", t.meetings),
        show("translate", t.translations),
      ],
    },
    {
      label: t.menuWindow,
      items: [
        { label: t.minimize, system: "Minimize", run: () => void w.minimize() },
        { label: t.maximize, system: "Fullscreen", run: () => void w.toggleMaximize() },
        { label: t.close, system: "CloseWindow", run: () => void w.close() },
      ],
    },
    { label: t.menuHelp, items: [{ label: t.about, run: settings("about") }, { label: t.checkUpdates, run: lookForUpdate }, { label: t.licenses, run: () => void s.run(api.openLink("licenses")) }] },
  ];
}

export function find() {
  useStore.setState({ narrow: false });
  requestAnimationFrame(() => document.querySelector<HTMLInputElement>(".search input")?.focus());
}

/** Runs the command of a key pressed with Ctrl or Command. The system handles the editing keys itself. */
export function shortcut(e: KeyboardEvent): boolean {
  if (!(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey) return false;
  const s = useStore.getState();
  if (s.ask || s.settings) return false;
  const key = e.key === "+" ? "=" : e.key.toUpperCase();
  const c = sections().flatMap((x) => x.items).find((x): x is Command => x !== "line" && x.key === key && !x.system);
  if (!c) return false;
  if (!c.disabled) c.run();
  return true;
}

export function AppMenu({ t }: { t: Text }) {
  const items = (): Item[] =>
    sections().map((s) => ({
      label: s.label,
      items: s.items.map((c) => (c === "line" ? c : { label: c.label, hint: c.key && `Ctrl+${c.key}`, checked: c.checked, disabled: c.disabled, onClick: c.run })),
    }));
  return <span className="app-menu"><MenuButton icon="menu" label={t.menu} items={items} /></span>;
}

/** Puts the same commands in the macOS menu bar. */
export function useMenuBar() {
  const { t, app, page, narrow, filter, past, ahead } = useStore();
  const theme = app?.settings.theme;
  useEffect(() => {
    if (app?.os !== "macos") return;
    void (async () => {
      const parts = sections();
      const build = async (s: Section) =>
        Submenu.new({
          text: s.label,
          items: await Promise.all(
            s.items
              .filter((c) => c === "line" || c.system !== "Quit")
              .map((c) => {
                if (c === "line") return PredefinedMenuItem.new({ item: "Separator" });
                if (c.system) return PredefinedMenuItem.new({ item: c.system, text: c.label });
                const o = { text: c.label, enabled: !c.disabled, accelerator: c.key && `Cmd+${c.key}`, action: c.run };
                return c.checked == null ? MenuItem.new(o) : CheckMenuItem.new({ ...o, checked: c.checked });
              }),
          ),
        });
      const first = await Submenu.new({
        text: "Tiny Parley",
        items: await Promise.all([
          MenuItem.new({ text: t.about, action: () => useStore.setState({ settings: "about" }) }),
          MenuItem.new({ text: t.checkUpdates, action: lookForUpdate }),
          PredefinedMenuItem.new({ item: "Separator" }),
          PredefinedMenuItem.new({ item: "Hide" }),
          PredefinedMenuItem.new({ item: "HideOthers" }),
          PredefinedMenuItem.new({ item: "ShowAll" }),
          PredefinedMenuItem.new({ item: "Separator" }),
          PredefinedMenuItem.new({ item: "Quit", text: t.quit }),
        ]),
      });
      await (await Menu.new({ items: [first, ...(await Promise.all(parts.map(build)))] })).setAsAppMenu();
    })();
  }, [t, app?.os, theme, page, narrow, filter, past, ahead]);
}
