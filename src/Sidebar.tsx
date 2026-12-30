import { useRef } from "react";
import type { Entry, Kind } from "./api";
import { Corner } from "./Frame";
import { Icon, type IconName } from "./icons";
import { type Text, clock, length } from "./i18n";
import { useStore } from "./store";

function day(e: Entry, t: Text, lang: string): string {
  const start = new Date();
  start.setHours(0, 0, 0, 0);
  const ago = Math.ceil((start.getTime() - e.started) / 86_400_000);
  if (ago <= 0) return t.today;
  if (ago === 1) return t.yesterday;
  if (ago <= 7) return t.week;
  const s = new Date(e.started).toLocaleDateString(lang, { month: "long", year: "numeric" });
  return s[0].toUpperCase() + s.slice(1);
}

function Line({ e }: { e: Entry }) {
  const { t, page, go, app } = useStore();
  // only the clock: the rest of a live recording changes 12 times a second
  const elapsed = useStore((s) => Math.floor(s.live[e.id]?.elapsed ?? 0));
  const on = page.name === "recording" && page.id === e.id;
  const d = new Date(e.started);
  const recent = Date.now() - e.started < 8 * 86_400_000;
  const when = d.toLocaleString(app?.lang, recent ? { hour: "2-digit", minute: "2-digit", hour12: false } : { day: "numeric", month: "numeric" });
  return (
    <button type="button" className="entry" aria-current={on || undefined} onClick={() => go({ name: "recording", id: e.id })}>
      <span className="entry-title">{e.title}</span>
      {e.status === "recording" ? (
        <span className="entry-sub rec"><i />{t.recordingNow} {clock(elapsed)}</span>
      ) : e.status === "processing" ? (
        <span className="entry-sub">{t.processing}…</span>
      ) : (
        <span className="entry-sub">
          {when} · {length(e.duration, t)}
        </span>
      )}
      {e.snippet && <span className="entry-snippet">{e.snippet}</span>}
    </button>
  );
}

export function Search() {
  const { t, query, find } = useStore();
  const search = useRef<HTMLInputElement>(null);
  return (
    <label className="search">
      <Icon name="search" size={17} />
      <input ref={search} value={query} placeholder={t.search} aria-label={t.search} spellCheck={false} onChange={(e) => find(e.target.value)}
        onKeyDown={(e) => e.key === "Escape" && find("")} />
      {query && (
        <button type="button" aria-label={t.cancel} onClick={() => { find(""); search.current?.focus(); }}>
          <Icon name="close" size={11} />
        </button>
      )}
    </label>
  );
}

/** Recordings that match the search and the filter, by day. */
export function Entries() {
  const { t, app, entries, filter, query } = useStore();
  const shown = entries.filter((e) => !filter || e.kind === filter);
  const groups = new Map<string, Entry[]>();
  for (const e of shown) {
    const g = day(e, t, app?.lang ?? "vi");
    groups.set(g, [...(groups.get(g) ?? []), e]);
  }
  return (
    <div className="entries">
      {[...groups].map(([name, list]) => (
        <section key={name}>
          <h4>{name}</h4>
          {list.map((e) => <Line key={e.id} e={e} />)}
        </section>
      ))}
      {!shown.length && <p className="none">{query ? t.noResults : t.noRecordings}</p>}
    </div>
  );
}

export function Sidebar() {
  const { t, app, page, go, entries, filter } = useStore();
  const filters: { kind: Kind | null; label: string; icon: IconName; color: string }[] = [
    { kind: null, label: t.all, icon: "tray", color: "var(--blue)" },
    { kind: "meeting", label: t.meetings, icon: "people", color: "var(--orange)" },
    { kind: "translate", label: t.translations, icon: "translate", color: "var(--green)" },
  ];
  const count = (k: Kind | null) => entries.filter((e) => !k || e.kind === k).length;
  return (
    <aside className="sidebar">
      <div className="sidebar-top" data-tauri-drag-region>
        <Corner />
      </div>
      <button type="button" className="side-row new" aria-current={page.name === "new" || undefined} onClick={() => go({ name: "new" })}>
        <Icon name="plus" size={17} />
        <span className="grow">{t.newRecording}</span>
        <kbd>{app?.os === "macos" ? "⌘N" : "Ctrl+N"}</kbd>
      </button>
      <Search />
      <nav className="filters">
        {filters.map((f) => (
          <button key={f.label} type="button" aria-pressed={filter === f.kind} onClick={() => useStore.setState({ filter: f.kind })}>
            <span className="filter-icon" style={{ color: f.color }}><Icon name={f.icon} size={17} /></span>
            <span className="grow">{f.label}</span>
            <span className="count">{count(f.kind) || ""}</span>
          </button>
        ))}
      </nav>
      <Entries />
      <div className="sidebar-bottom">
        <button type="button" className="side-row" aria-haspopup="dialog" onClick={() => useStore.setState({ settings: "general" })}>
          <Icon name="gear" size={17} />
          {t.settings}
        </button>
      </div>
    </aside>
  );
}
