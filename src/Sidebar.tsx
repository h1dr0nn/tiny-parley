import { useRef, useState } from "react";
import { type Entry, type Kind, type Lang, api, isPhone } from "./api";
import { lookForUpdate } from "./AppMenu";
import { modelNames } from "./Download";
import { Icon, type IconName } from "./icons";
import { type Text, clock, length } from "./i18n";
import { modelName } from "./models";
import { TextSize, ThemePicker } from "./Settings";
import { type SettingsTab, askTrash, useStore } from "./store";
import { ContextMenu, type Item, MenuButton, Parts } from "./ui";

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
  const { t, page, go, app, run, reload } = useStore();
  // only the clock: the rest of a live recording changes 12 times a second
  const elapsed = useStore((s) => Math.floor(s.live[e.id]?.elapsed ?? 0));
  const on = page.name === "recording" && page.id === e.id;
  const d = new Date(e.started);
  const recent = Date.now() - e.started < 8 * 86_400_000;
  const when = d.toLocaleString(app?.lang, recent ? { hour: "2-digit", minute: "2-digit", hour12: false } : { day: "numeric", month: "numeric" });
  const [name, setName] = useState<string | null>(null);
  const [at, setAt] = useState<{ x: number; y: number } | null>(null);
  const box = useRef<HTMLButtonElement>(null);
  const rename = () => setName(e.title);
  const saved = () => {
    const title = name?.trim();
    if (!title || title === e.title) return setName(null);
    void run(api.setTitle(e.id, title)).then(reload).then(() => setName(null));
  };
  const items: Item[] = [
    { label: t.rename, icon: "pencil", hint: isPhone ? undefined : "F2", onClick: rename },
    ...(isPhone ? [] : ([{ label: t.openFolder, icon: "folder", onClick: () => void run(api.reveal(e.id)) }] as Item[])),
    "line",
    { label: t.trash, icon: "trash", danger: true, disabled: e.status !== "ready", onClick: () => askTrash(e.id) },
  ];
  const sub =
    e.status === "recording" ? (
      <span className="entry-sub rec"><i />{t.recordingNow} {clock(elapsed)}</span>
    ) : e.status === "processing" ? (
      <span className="entry-sub">{t.processing}…</span>
    ) : (
      <span className="entry-sub">
        <Parts of={[when, length(e.duration, t)]} />
      </span>
    );
  if (name != null)
    return (
      <div className="entry renaming">
        <input value={name} aria-label={t.rename} spellCheck={false} autoFocus onFocus={(x) => x.currentTarget.select()} onChange={(x) => setName(x.target.value)} onBlur={saved}
          onKeyDown={(x) => {
            if (x.key === "Enter" && !x.nativeEvent.isComposing) x.currentTarget.blur();
            if (x.key === "Escape") setName(null);
          }}
        />
        {sub}
      </div>
    );
  return (
    <div className="entry-row" data-open={at != null || undefined}
      onContextMenu={(x) => {
        if ((x.target as Element).closest(".popover")) return;
        // the menu key has no pointer
        const r = box.current!.getBoundingClientRect();
        setAt(x.clientX || x.clientY ? { x: x.clientX, y: x.clientY } : { x: r.left + 20, y: r.bottom });
      }}
      onKeyDown={(x) => {
        if (x.target !== box.current) return;
        if (x.key === "F2") rename();
        if (x.key === "Delete" && e.status === "ready") askTrash(e.id);
      }}
    >
      <button type="button" className="entry" ref={box} aria-current={on || undefined} onClick={() => go({ name: "recording", id: e.id })} onDoubleClick={isPhone ? undefined : rename}>
        <span className="entry-title">{e.title}</span>
        {sub}
        {e.snippet && <span className="entry-snippet">{e.snippet}</span>}
      </button>
      <span className="entry-more"><MenuButton icon="more" label={t.more} items={items} /></span>
      {at && <ContextMenu at={at} items={items} onClose={() => setAt(null)} />}
    </div>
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

/** The foot of the sidebar: what is changed often, and the way to everything else. */
function Quick() {
  const { t, app, run, save, update } = useStore();
  if (!app) return null;
  const s = app.settings;
  const settings = (tab: SettingsTab) => () => useStore.setState({ settings: tab });
  const web = (link: string) => () => void run(api.openLink(link));
  const language = (ui: Lang, label: string): Item => ({ label, checked: app.lang === ui, onClick: () => void save({ ui }) });
  const model = s.provider === "local" ? modelNames[app.localModel] : s.provider && s.models[s.provider] ? modelName(s.models[s.provider]!) : undefined;
  const items = (): Item[] => [
    ...(update.state === "found" ? [{ label: t.updateFound(update.found.version), icon: "refresh", onClick: settings("about") } as Item, "line" as const] : []),
    { label: t.appearance, icon: "sun", control: <ThemePicker /> },
    { label: t.textSizeShort, icon: "text", control: <TextSize /> },
    { label: t.languageShort, icon: "globe", hint: app.lang === "vi" ? "Tiếng Việt" : "English", items: [language("en", "English"), language("vi", "Tiếng Việt")] },
    "line",
    { label: `${t.settings}…`, icon: "gear", hint: app.os === "macos" ? "⌘," : "Ctrl+,", onClick: settings("general") },
    { label: t.models, icon: "chip", hint: model, onClick: settings("models") },
    { label: t.openRecordings, icon: "folder", onClick: () => void run(api.reveal(null)) },
    "line",
    {
      label: t.menuHelp,
      icon: "help",
      items: [
        { label: t.about, onClick: settings("about") },
        { label: t.checkUpdates, onClick: lookForUpdate },
        "line",
        { label: t.reportProblem, onClick: web("issues") },
        { label: t.sourceCode, onClick: web("source") },
        { label: t.licenses, onClick: web("licenses") },
      ],
    },
  ];
  return (
    <MenuButton label={t.quickMenu} className="side-row quick-open" items={items}>
      <span className="app-icon" />
      <span className="grow">Tiny Parley</span>
      {update.state === "found" ? <span className="dot" /> : <span className="hint num">{app.version}</span>}
      <Icon name="chevrons" size={14} />
    </MenuButton>
  );
}

export function Sidebar() {
  const { t, app, page, go, entries, filter, narrow } = useStore();
  const filters: { kind: Kind | null; label: string; icon: IconName; color: string }[] = [
    { kind: null, label: t.all, icon: "tray", color: "var(--blue)" },
    { kind: "meeting", label: t.meetings, icon: "people", color: "var(--orange)" },
    { kind: "translate", label: t.translations, icon: "translate", color: "var(--green)" },
  ];
  const count = (k: Kind | null) => entries.filter((e) => !k || e.kind === k).length;
  return (
    <aside className="sidebar" inert={narrow}>
      <div className="sidebar-top" data-tauri-drag-region />
      <button type="button" className="side-row new" aria-current={page.name === "new" || undefined} onClick={() => go({ name: "new" })}>
        <Icon name="plus" size={17} />
        <span className="grow">{t.newRecording}</span>
        <kbd>{app?.os === "macos" ? "⌘N" : "Ctrl+N"}</kbd>
      </button>
      <button type="button" className="side-row new" aria-current={page.name === "add" || undefined} onClick={() => go({ name: "add" })}>
        <Icon name="import" size={17} />
        <span className="grow">{t.addRecording}</span>
        <kbd>{app?.os === "macos" ? "⌘O" : "Ctrl+O"}</kbd>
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
        <Quick />
      </div>
    </aside>
  );
}
