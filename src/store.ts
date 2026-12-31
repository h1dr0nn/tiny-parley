import { listen } from "@tauri-apps/api/event";
import { create } from "zustand";
import {
  type AppState,
  type EngineEvent,
  type Entry,
  type Found,
  type Kind,
  type Lang,
  type ModelName,
  type Opened,
  type Settings,
  api,
  isPhone,
} from "./api";
import { type Text, explain, textsOf } from "./i18n";

/** What a recording in progress shows on top of the saved data. */
export interface Live {
  elapsed: number;
  paused: boolean;
  levels: number[];
  /** Recent loudness per track, newest last. */
  history: number[][];
  partial: Record<number, { start: number; lang: Lang; text: string; translation: string }>;
  lost: Record<number, boolean>;
  step: keyof Text["steps"] | null;
  /** How much of the step, 0 to 1, when that is known. */
  done: number | null;
}

const HISTORY = 48;
const quiet = (): Live => ({ elapsed: 0, paused: false, levels: [], history: [], partial: {}, lost: {}, step: null, done: null });

/** On a phone the list of recordings is a page of its own, and the first one. */
export type Page = { name: "list" } | { name: "new" } | { name: "add" } | { name: "recording"; id: string };
export const home: Page = { name: isPhone ? "list" : "new" };
export type SettingsTab = "general" | "models" | "about";

/** Where looking for a newer version of the app stands. `have`: bytes downloaded. */
export type Update = { state: "idle" | "checking" | "none" } | { state: "failed"; why: string } | { state: "found"; found: Found; have?: number };

export interface Ask {
  title: string;
  text: string;
  ok: string;
  cancel?: string;
  danger?: boolean;
  run: () => void;
}

interface Store {
  app: AppState | null;
  t: Text;
  page: Page;
  filter: Kind | null;
  query: string;
  entries: Entry[];
  /** The recording on screen. */
  open: Opened | null;
  live: Record<string, Live>;
  /** Text of summaries being written. */
  drafts: Record<string, string>;
  downloads: Partial<Record<ModelName, number>>;
  update: Update;
  /** Files on the page that adds them. */
  files: string[];
  notice: { text: string; bad: boolean } | null;
  ask: Ask | null;
  /** The settings window, when it is open. */
  settings: SettingsTab | null;
  /** The sidebar is hidden. */
  narrow: boolean;
  /** Pages to go back and forward to, nearest last. */
  past: Page[];
  ahead: Page[];

  init: () => Promise<void>;
  refresh: () => Promise<void>;
  reload: () => Promise<void>;
  go: (p: Page) => void;
  /** Puts files on the page that adds them and opens it. */
  addFiles: (paths: string[]) => void;
  step: (d: 1 | -1) => void;
  find: (query: string) => void;
  save: (s: Partial<Settings>) => Promise<void>;
  /** Runs a backend call and shows its error. Resolves to whether it worked. */
  run: (p: Promise<unknown>) => Promise<boolean>;
  tell: (text: string, bad?: boolean) => void;
  download: (m: ModelName) => Promise<void>;
  /** Resolves to whether GitHub answered. When `quiet`, only an answer changes what is shown. */
  checkUpdate: (quiet?: boolean) => Promise<boolean>;
  installUpdate: () => Promise<void>;
}

/** Kinds of files that can be added. What is inside decides in the end. */
export const fileKinds = ["m4a", "mp3", "wav", "aac", "flac", "ogg", "oga", "opus", "aif", "aiff", "caf", "mp4", "m4v", "mov", "mkv", "webm"];
// on a phone the picker shows only sound and video, sometimes without an ending
const canAdd = (path: string) => isPhone || fileKinds.includes(path.split(".").pop()!.toLowerCase());

const UPDATE_EVERY = 6 * 3600_000;
const UPDATE_RETRY = 15 * 60_000;

let noticeTimer = 0;

export const useStore = create<Store>((set, get) => ({
  app: null,
  t: textsOf("en"),
  page: home,
  filter: null,
  query: "",
  entries: [],
  open: null,
  live: {},
  drafts: {},
  downloads: {},
  update: { state: "idle" },
  files: [],
  notice: null,
  ask: null,
  settings: null,
  narrow: false,
  past: [],
  ahead: [],

  init: async () => {
    await listen<{ id: string; event: EngineEvent }>("engine", (m) => handle(m.payload.id, m.payload.event));
    await listen<{ which: ModelName | "app"; have: number }>("download", ({ payload: p }) =>
      set((s) => {
        if (p.which !== "app") return { downloads: { ...s.downloads, [p.which]: p.have } };
        return s.update.state === "found" ? { update: { ...s.update, have: p.have } } : {};
      }),
    );
    await listen("closing", () => {
      const { t } = get();
      set({
        ask: { title: t.closeAsk, text: t.closeHint, ok: t.closeStop, cancel: t.keepRecording, danger: true, run: api.quit },
      });
    });
    await get().refresh();
    // a timer stands still while the computer sleeps, so the clock decides, also when the app comes to the front
    let next = Date.now() + 5_000;
    const look = async () => {
      if (Date.now() < next || !navigator.onLine || get().app?.settings.manualUpdates) return;
      next = Date.now() + UPDATE_RETRY;
      if (await get().checkUpdate(true)) next = Date.now() + UPDATE_EVERY;
    };
    window.setTimeout(look, 6_000);
    window.setInterval(look, 5 * 60_000);
    for (const e of ["focus", "online"]) window.addEventListener(e, () => void look());
    document.addEventListener("visibilitychange", () => void look());
  },

  refresh: async () => {
    const [app, entries] = await Promise.all([api.state(), api.list(get().query)]);
    set({ app, entries, t: textsOf(app.lang) });
  },

  reload: async () => {
    const p = get().page;
    if (p.name === "recording") {
      const m = await api.get(p.id).catch(() => null);
      const now = get().page;
      if (now.name === "recording" && now.id === p.id) set(m ? { open: m } : { open: null, page: home });
    }
    const query = get().query;
    const entries = await api.list(query).catch(() => null);
    if (entries && get().query === query) set({ entries });
  },

  go: (page) => {
    const now = get().page;
    if (page.name === now.name && (page.name !== "recording" || (now.name === "recording" && now.id === page.id))) return;
    set((s) => ({ page, open: null, past: [...s.past, now].slice(-50), ahead: [] }));
    if (page.name === "recording") void get().reload();
  },

  addFiles: (paths) => {
    // parts are usually numbered, and a drop has them in any order
    const name = (p: string) => p.split(/[\\/]/).pop()!;
    const good = paths.filter(canAdd).sort((a, b) => name(a).localeCompare(name(b), undefined, { numeric: true }));
    if (paths.length && !good.length) return get().tell(get().t.errors.kind, true);
    set((s) => ({ files: [...new Set([...s.files, ...good])] }));
    get().go({ name: "add" });
  },

  step: (d) => {
    const { page: now, past, ahead } = get();
    const page = (d < 0 ? past : ahead).at(-1);
    if (!page) return;
    set({ page, open: null, past: d < 0 ? past.slice(0, -1) : [...past, now], ahead: d < 0 ? [...ahead, now] : ahead.slice(0, -1) });
    if (page.name === "recording") void get().reload();
  },

  find: (query) => {
    set({ query });
    void api.list(query).then((entries) => get().query === query && set({ entries }));
  },

  save: async (s) => {
    const app = get().app;
    if (!app) return;
    // shown at once, and the next change builds on it
    const settings = { ...app.settings, ...s };
    set({ app: { ...app, settings } });
    await get().run(api.saveSettings(settings));
    await get().refresh();
  },

  run: async (p) => {
    try {
      await p;
      return true;
    } catch (e) {
      const { t, tell } = get();
      // Android does not ask again after a second refusal, so the way out is its settings
      if (/microphone not allowed/.test(String(e))) {
        set({ ask: { title: t.micAsk, text: t.micAskHint, ok: t.openSettings, run: () => void get().run(api.openLink("sound")) } });
      } else tell(explain(e, t), true);
      return false;
    }
  },

  tell: (text, bad = false) => {
    window.clearTimeout(noticeTimer);
    set({ notice: { text, bad } });
    noticeTimer = window.setTimeout(() => set({ notice: null }), bad ? 8000 : 2500);
  },

  download: async (m) => {
    set((s) => ({ downloads: { ...s.downloads, [m]: 0 } }));
    try {
      await api.downloadModel(m);
    } catch (e) {
      if (String(e) !== "cancelled") get().tell(explain(e, get().t), true);
    }
    set((s) => ({ downloads: { ...s.downloads, [m]: undefined } }));
    await get().refresh();
  },

  checkUpdate: async (quiet = false) => {
    const loading = () => {
      const u = get().update;
      return u.state === "found" && u.have != null;
    };
    if (get().update.state === "checking" || loading()) return false;
    if (!quiet) set({ update: { state: "checking" } });
    try {
      const found = await api.checkUpdate();
      // the download may have been started meanwhile
      if (!loading()) set({ update: found ? { state: "found", found } : { state: "none" } });
      return true;
    } catch (e) {
      if (!quiet) set({ update: { state: "failed", why: explain(e, get().t) } });
      return false;
    }
  },

  installUpdate: async () => {
    const u = get().update;
    if (u.state !== "found" || u.have != null) return;
    set({ update: { ...u, have: 0 } });
    try {
      await api.installUpdate();
    } catch (e) {
      if (String(e) !== "cancelled") get().tell(explain(e, get().t), true);
      set({ update: { state: "found", found: u.found } });
    }
  },
}));

function handle(id: string, e: EngineEvent) {
  const { getState: get, setState: set } = useStore;
  const live = (f: (l: Live) => Partial<Live>) =>
    set((s) => {
      const l = s.live[id] ?? quiet();
      return { live: { ...s.live, [id]: { ...l, ...f(l) } } };
    });
  const open = (f: (m: Opened) => Partial<Opened>) =>
    set((s) => (s.open?.id === id ? { open: { ...s.open, ...f(s.open) } } : {}));

  switch (e.type) {
    case "level":
      live((l) => ({
        elapsed: e.elapsed,
        paused: e.paused,
        levels: e.levels,
        history: e.levels.map((v, i) => [...(l.history[i] ?? []), v].slice(-HISTORY)),
      }));
      break;
    case "partial":
      live((l) => {
        const partial = { ...l.partial };
        if (e.text) {
          const was = partial[e.track];
          const translation = was?.start === e.start ? was.translation : "";
          partial[e.track] = { start: e.start, lang: e.lang, text: e.text, translation };
        } else delete partial[e.track];
        return { partial };
      });
      break;
    case "partialTranslation":
      live((l) => {
        const p = l.partial[e.track];
        return p ? { partial: { ...l.partial, [e.track]: { ...p, translation: e.text } } } : {};
      });
      break;
    case "segment":
      live((l) => {
        const partial = { ...l.partial };
        delete partial[e.segment.track];
        return { partial };
      });
      open((m) => ({
        segments: [...m.segments.filter((s) => s.id !== e.segment.id), e.segment].sort((a, b) => a.start - b.start),
      }));
      break;
    case "translation":
      open((m) => ({ segments: m.segments.map((s) => (s.id === e.id ? { ...s, translation: e.text } : s)) }));
      break;
    case "speakers": {
      const changed = new Map(e.changed);
      open((m) => ({
        speakers: e.speakers,
        segments: m.segments.map((s) => (changed.has(s.id) ? { ...s, speaker: changed.get(s.id) ?? null } : s)),
      }));
      break;
    }
    case "lost":
      live((l) => ({ lost: { ...l.lost, [e.track]: true } }));
      break;
    case "restored":
      live((l) => ({ lost: { ...l.lost, [e.track]: false } }));
      break;
    case "progress": {
      const first = get().live[id]?.step == null;
      live(() => ({ step: e.step, done: e.done, partial: {} }));
      if (first) {
        void get().refresh();
        void get().reload();
      }
      break;
    }
    case "problem":
      get().tell(explain(e.reason, get().t), true);
      break;
    case "failed":
      get().tell(explain(e.reason, get().t), true);
      finished(id);
      break;
    case "ready":
      finished(id);
      break;
    case "gone": {
      const { page, go } = get();
      if (page.name === "recording" && page.id === id) go(home);
      finished(id);
      break;
    }
    case "writing":
      set((s) => ({ drafts: { ...s.drafts, [id]: e.text } }));
      open(() => ({ writing: true }));
      break;
    case "summary": {
      if (e.problem) get().tell(explain(e.problem, get().t), true);
      const last = get().drafts[id];
      void get()
        .reload()
        .then(() =>
          set((s) => {
            // another one was started meanwhile
            if (s.drafts[id] !== last) return {};
            const drafts = { ...s.drafts };
            delete drafts[id];
            return { drafts };
          }),
        );
      break;
    }
  }
}

function finished(id: string) {
  useStore.setState((s) => {
    const live = { ...s.live };
    delete live[id];
    return { live };
  });
  void useStore.getState().refresh();
  void useStore.getState().reload();
}

export function askTrash(id: string) {
  const { t, go, run, refresh } = useStore.getState();
  useStore.setState({
    ask: {
      title: t.trashAsk,
      text: t.trashHint,
      ok: t.trash,
      danger: true,
      run: () => {
        // the file must not be open in the player when it is moved
        const { page } = useStore.getState();
        if (page.name === "recording" && page.id === id) go(home);
        window.setTimeout(() => void run(api.trash(id)).then(refresh), 150);
      },
    },
  });
}

/** Default names: people are numbered in the order they first spoke. */
export function speakerName(m: { speakers: Opened["speakers"] }, key: string | null, t: Text): string {
  const i = m.speakers.findIndex((s) => s.key === key);
  const s = m.speakers[i];
  if (!s) return t.unknown;
  if (s.name) return s.name;
  return `${t.speaker} ${i + 1}`;
}

export function speakerColor(m: { speakers: Opened["speakers"] }, key: string | null): string {
  const i = m.speakers.findIndex((s) => s.key === key);
  return i < 0 ? "var(--text-3)" : `var(--s${i % 8})`;
}
