import { convertFileSrc, invoke } from "@tauri-apps/api/core";

/** The phone version differs in layout and in what the system allows, not in what it does. */
export const isPhone = /Android/.test(globalThis.navigator?.userAgent ?? "");

export type Lang = "vi" | "en";
export type Kind = "meeting" | "translate";
export type Status = "recording" | "processing" | "ready";
export type Provider = "anthropic" | "openai" | "gemini" | "custom" | "claudecode" | "local";
export type Theme = "auto" | "light" | "dark";
export type LocalModel = "gemma" | "qwen";
export type ModelName = "translation" | LocalModel;

export type Source =
  | { type: "mic"; device: string | null }
  | { type: "system" }
  | { type: "app"; pid: number; name: string }
  | { type: "import"; path: string; more?: string[] }
  | { type: "file"; path: string; mic: boolean };

export interface Segment {
  id: number;
  track: number;
  start: number;
  end: number;
  lang: Lang;
  speaker: string | null;
  text: string;
  translation?: string;
}

export interface Speaker {
  key: string;
  name: string | null;
}

export interface Meeting {
  id: string;
  title: string;
  untitled: boolean;
  kind: Kind;
  status: Status;
  started: number;
  duration: number;
  lang: Lang | null;
  sources: Source[];
  /** Places in `sources` that are turned off. */
  off: number[];
  target: Lang | null;
  terms: string[];
  speakers: Speaker[];
  segments: Segment[];
  peaks: number[];
  summary: string | null;
  template: string | null;
  problem: string | null;
}

export type Opened = Meeting & { writing: boolean; folder: string | null };

export interface Entry {
  id: string;
  title: string;
  kind: Kind;
  status: Status;
  started: number;
  duration: number;
  speakers: number;
  summarized: boolean;
  snippet: string | null;
}

export interface Settings {
  ui: Lang | null;
  theme: Theme;
  /** Size of the transcript's text in pixels. 0: the usual one. */
  textSize: number;
  folder: string | null;
  provider: Provider | null;
  models: Partial<Record<Provider, string>>;
  baseUrl: string;
  manualSummary: boolean;
  summaryLang: Lang | null;
  instructions: string;
  terms: string[];
  /** Does not look for a newer version by itself. */
  manualUpdates: boolean;
  /** The first-run pages were seen. */
  welcomed: boolean;
}

export interface ModelState {
  ready: boolean;
  downloading: boolean;
  size: number;
}

export interface AppState {
  settings: Settings;
  lang: Lang;
  folder: string;
  os: string;
  perApp: boolean;
  version: string;
  translation: ModelState;
  gemma: ModelState;
  qwen: ModelState;
  /** Which of these two writes summaries. */
  localModel: LocalModel;
  claudeCode: boolean;
  keys: Provider[];
  canSummarize: boolean;
  active: string[];
}

/** A newer version of the app. */
export interface Found {
  version: string;
  size: number;
  /** The first points of its notes, in English. */
  news: string[];
}

export interface Device {
  id: string;
  name: string;
  default: boolean;
}

export interface RunningApp {
  pid: number;
  name: string;
  active: boolean;
}

export interface Start {
  kind: Kind;
  title: string;
  lang: Lang | null;
  sources: Source[];
  target: Lang | null;
  terms: string[];
}

/** Files that are added instead of recorded, as the parts of one recording. */
export type Import = Omit<Start, "sources"> & { paths: string[] };

export type EngineEvent =
  | { type: "level"; levels: number[]; elapsed: number; paused: boolean }
  | { type: "partial"; track: number; start: number; lang: Lang; text: string }
  | { type: "partialTranslation"; track: number; text: string }
  | { type: "segment"; segment: Segment }
  | { type: "translation"; id: number; text: string }
  | { type: "speakers"; speakers: Speaker[]; changed: [number, string | null][] }
  | { type: "lost"; track: number; reason: string }
  | { type: "restored"; track: number }
  | { type: "progress"; step: "waiting" | "read" | "listen" | "text" | "speakers" | "translation" | "audio" | "documents"; done: number | null }
  | { type: "gone" }
  | { type: "problem"; reason: string }
  | { type: "ready" }
  | { type: "failed"; reason: string }
  | { type: "writing"; text: string }
  | { type: "summary"; problem: string | null };

export const api = {
  state: () => invoke<AppState>("state"),
  sources: () => invoke<{ mics: Device[]; apps: RunningApp[] }>("sources"),
  list: (query: string) => invoke<Entry[]>("list", { query }),
  get: (id: string) => invoke<Opened>("get", { id }),
  start: (options: Start) => invoke<Meeting>("start", { options }),
  importFiles: (options: Import) => invoke<Meeting>("import_files", { options }),
  cancelImport: (id: string) => invoke<void>("cancel_import", { id }),
  stop: (id: string) => invoke<void>("stop", { id }),
  setSource: (id: string, track: number, source: Source | null) => invoke<void>("set_source", { id, track, source }),
  setTarget: (id: string, target: Lang | null) => invoke<void>("set_target", { id, target }),
  pause: (id: string, paused: boolean) => invoke<void>("pause", { id, paused }),
  setTitle: (id: string, title: string) => invoke<void>("set_title", { id, title }),
  nameSpeaker: (id: string, key: string, name: string) => invoke<void>("name_speaker", { id, key, name }),
  mergeSpeakers: (id: string, from: string, to: string) => invoke<void>("merge_speakers", { id, from, to }),
  moveSegment: (id: string, segment: number, to: string | null) => invoke<void>("move_segment", { id, segment, to }),
  editSegment: (id: string, segment: number, text: string, translation: string | null) =>
    invoke<void>("edit_segment", { id, segment, text, translation }),
  editSummary: (id: string, text: string) => invoke<void>("edit_summary", { id, text }),
  summarize: (id: string, template: string, extra: string, lang: Lang | null) =>
    invoke<void>("summarize", { id, template, extra, lang }),
  cancelSummary: (id: string) => invoke<void>("cancel_summary", { id }),
  export: (id: string, what: "transcript" | "summary" | "audio", path: string) =>
    invoke<void>("export", { id, what, path }),
  reveal: (id: string | null) => invoke<void>("reveal", { id }),
  trash: (id: string) => invoke<void>("trash", { id }),
  audio: async (id: string) => {
    const p = await invoke<string | null>("audio", { id });
    return p && convertFileSrc(p);
  },
  saveSettings: (settings: Settings) => invoke<void>("save_settings", { settings }),
  setKey: (provider: Provider, key: string) => invoke<void>("set_key", { provider, key }),
  listModels: (provider: Provider, baseUrl: string) => invoke<string[]>("list_models", { provider, baseUrl }),
  claudeLogin: () => invoke<void>("claude_login"),
  testModel: () => invoke<void>("test_model"),
  downloadModel: (which: ModelName) => invoke<void>("download_model", { which }),
  cancelDownload: (which: ModelName) => invoke<void>("cancel_download", { which }),
  removeModel: (which: ModelName) => invoke<void>("remove_model", { which }),
  clipboard: () => invoke<string>("clipboard"),
  openLink: (link: string) => invoke<void>("open_link", { link }),
  quit: () => invoke<void>("quit"),
  /** Null when this is the newest version. */
  checkUpdate: () => invoke<Found | null>("check_update"),
  openUpdate: () => invoke<void>("open_update"),
  /** Ends the app when it worked. */
  installUpdate: () => invoke<void>("install_update"),
  cancelUpdate: () => invoke<void>("cancel_update"),
  /** Phone only: files the person chose, copied to where the app can read them. */
  pick: () => invoke<string[]>("pick"),
  /** Phone only. Resolves to false when the user went back. */
  send: (id: string, what: "transcript" | "summary" | "audio", name: string, share: boolean) => invoke<boolean>("send", { id, what, name, share }),
  look: (theme: "light" | "dark", lang: Lang) => invoke<void>("look", { theme, lang }),
  insets: () => invoke<string>("insets"),
  leave: () => invoke<void>("leave"),
  licenses: () => invoke<string>("licenses"),
};
