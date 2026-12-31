import { getCurrentWindow } from "@tauri-apps/api/window";
import { type ReactNode, useEffect, useState } from "react";
import { AppMenu } from "./AppMenu";
import { isPhone } from "./api";
import { home, useStore } from "./store";
import { IconButton } from "./ui";
import { Downloads } from "./Downloads";

/** Minimise, maximise and close as Windows has them. On macOS the system draws its own. */
export function WindowButtons() {
  const t = useStore((s) => s.t);
  const mac = useStore((s) => s.app?.os === "macos");
  const [full, setFull] = useState(false);
  useEffect(() => {
    if (mac) return;
    const w = getCurrentWindow();
    const look = () => void w.isMaximized().then(setFull);
    look();
    const off = w.onResized(look);
    return () => void off.then((f) => f());
  }, [mac]);
  if (mac) return null;
  const w = getCurrentWindow();
  return (
    <div className="window-buttons">
      <button type="button" tabIndex={-1} aria-label={t.minimize} onClick={() => void w.minimize()}>
        <svg viewBox="0 0 10 10"><path d="M0 5.5h10" /></svg>
      </button>
      <button type="button" tabIndex={-1} aria-label={full ? t.restore : t.maximize} onClick={() => void w.toggleMaximize()}>
        <svg viewBox="0 0 10 10">
          {full ? <path d="M.5 3.5a1 1 0 0 1 1-1h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1zM2.8.5h4.7a2 2 0 0 1 2 2v4.7" /> : <rect x=".5" y=".5" width="9" height="9" rx="1" />}
        </svg>
      </button>
      <button type="button" tabIndex={-1} className="close" aria-label={t.close} onClick={() => void w.close()}>
        <svg viewBox="0 0 10 10"><path d="m.5.5 9 9M9.5.5l-9 9" /></svg>
      </button>
    </div>
  );
}

/** Menu, sidebar, back and forward: they stay at the top left, whether the sidebar is there or not. */
export function Corner() {
  const { t, app, narrow, past, ahead, step } = useStore();
  return (
    <div className="corner">
      {app?.os !== "macos" && <AppMenu t={t} />}
      <IconButton icon="sidebar" label={narrow ? t.showSidebar : t.hideSidebar} onClick={() => useStore.setState({ narrow: !narrow })} />
      <IconButton icon="back" label={t.back} disabled={!past.length} onClick={() => step(-1)} />
      <IconButton icon="forward" label={t.forward} disabled={!ahead.length} onClick={() => step(1)} />
    </div>
  );
}

export function Toolbar({ children }: { children?: ReactNode }) {
  const { t, go } = useStore();
  return (
    <header className="toolbar" data-tauri-drag-region>
      {isPhone && <IconButton icon="back" label={t.back} onClick={() => go(home)} />}
      {children}
      {!isPhone && <Downloads />}
    </header>
  );
}
