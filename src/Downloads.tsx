import { useEffect, useRef, useState } from "react";
import { type Found, type ModelName, api, isPhone } from "./api";
import { Download, modelNames } from "./Download";
import { bytes } from "./i18n";
import { Icon } from "./icons";
import { useStore } from "./store";
import { Button, Parts, Popover, Progress, Row, Tip } from "./ui";

/** A new version on its way. */
export function Loading({ found, have }: { found: Found; have: number }) {
  const { t, app } = useStore();
  const all = have >= found.size;
  if (!app) return null;
  return (
    <Row stacked label={
      <span className="split">
        <span>{all ? t.installing : t.updateLoading(found.version)}</span>
        {!all && <span className="num dim">{bytes(have, app.lang)} / {bytes(found.size, app.lang)}</span>}
      </span>
    }>
      <div className="download">
        <Progress value={all ? null : have / found.size} />
        <Button disabled={all} onClick={() => void api.cancelUpdate()}>{t.cancel}</Button>
      </div>
    </Row>
  );
}

/** At the right end of the toolbar, only while something is being downloaded or a newer version is out. */
export function Downloads() {
  const { t, app, entries, downloads, run, update: u, installUpdate } = useStore();
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const models = (Object.keys(modelNames) as ModelName[]).filter((m) => downloads[m] != null || app?.[m].downloading);
  const found = u.state === "found" ? u.found : null;
  const have = u.state === "found" ? u.have : undefined;
  const there = !!found || models.length > 0;
  // the next one does not open by itself
  useEffect(() => {
    if (!there) setOpen(false);
  }, [there]);
  if (!app || !there) return null;

  const parts = models.map((m) => [downloads[m] ?? 0, app[m].size]);
  if (found && have != null) parts.push([have, found.size]);
  const [got, all] = parts.reduce(([a, b], [x, y]) => [a + x, b + y], [0, 0]);
  const label = parts.length ? t.downloading : t.updateFound(found!.version);
  // the app closes for the update, which has to wait for these
  const busy = !isPhone && (app.active.length > 0 || entries.some((e) => e.status !== "ready"));
  const close = () => {
    setOpen(false);
    button.current?.focus({ preventScroll: true });
  };
  return (
    <span className="downloads">
      <Tip label={label}>
        <button ref={button} type="button" className={open ? "icon-btn on" : "icon-btn"} aria-label={label} aria-haspopup="dialog" aria-expanded={open} onClick={() => setOpen(!open)}>
          {!parts.length ? <Icon name="download" size={20} /> : (
            <svg className="icon" width="20" height="20" viewBox="0 0 20 20" aria-hidden="true">
              <circle cx="10" cy="10" r="7.2" opacity=".25" />
              <circle cx="10" cy="10" r="7.2" pathLength="1" strokeDasharray={`${got / all} 1`} transform="rotate(-90 10 10)" />
              <path d="M10 6.8v6M7.6 10.4l2.4 2.4 2.4-2.4" />
            </svg>
          )}
        </button>
      </Tip>
      {open && (
        <Popover anchor={button} align="end" className="downloads-box" onClose={close}>
          {models.map((m) => <Download key={m} which={m} />)}
          {found && have != null && <Loading found={found} have={have} />}
          {found && have == null && (
            <section>
              <h3>{t.updateFound(found.version)}</h3>
              <small><Parts of={[t.youHave(app.version), bytes(found.size, app.lang)]} /></small>
              {found.news.length > 0 && <ul lang="en">{found.news.map((n) => <li key={n}>{n}</li>)}</ul>}
              {busy && <p>{t.errors.updateBusy}</p>}
              <div className="update-actions">
                {!isPhone && <Button onClick={() => void run(api.openUpdate())}>{t.whatsNew}</Button>}
                <Button kind="primary" disabled={busy} onClick={() => (isPhone ? void run(api.openUpdate()) : void installUpdate())}>{isPhone ? t.download : t.updateNow}</Button>
              </div>
            </section>
          )}
        </Popover>
      )}
    </span>
  );
}
