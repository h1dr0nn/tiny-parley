import { useEffect, useState } from "react";
import { Toolbar } from "./Frame";
import { type Device, type Kind, type Lang, type RunningApp, type Source, api, isPhone } from "./api";
import { Download } from "./Download";
import type { IconName } from "./icons";
import type { Text } from "./i18n";
import { useStore } from "./store";
import { Group, IconButton, type Item, MenuButton, Row, Segmented, Select, Spinner, Switch, TextField } from "./ui";
import { Icon } from "./icons";

export const same = (a: Source, b: Source) =>
  a.type === b.type &&
  (a.type !== "mic" || a.device === (b as typeof a).device) &&
  (a.type !== "app" || a.pid === (b as typeof a).pid);

/** Always listed and only turned on or off. Everything else is added and removed. */
const usual: Source[] = [{ type: "mic", device: null }, { type: "system" }];

/** The last choice, kept while the app is open. */
let last: { kind: Kind; sources: Source[]; lang: Lang | "auto"; target: Lang | "auto" } = {
  kind: "meeting",
  sources: isPhone ? usual.slice(0, 1) : usual,
  lang: "auto",
  target: "auto",
};

export const sourceIcon: Record<Source["type"], IconName> = { mic: "mic", system: "computer", app: "app", file: "doc" };

/** Microphones and apps there are now. `look` asks again. */
export function useSources() {
  const [found, setFound] = useState<{ mics: Device[]; apps: RunningApp[] }>({ mics: [], apps: [] });
  const look = () => void api.sources().then(setFound).catch(() => {});
  useEffect(look, []);
  return { ...found, look };
}

/** Everything there is to listen to, as menu items. */
export function sourceItems(t: Text, perApp: boolean, found: { mics: Device[]; apps: RunningApp[] }, has: (s: Source) => boolean, pick: (s: Source) => void) {
  const item = (s: Source): Item => ({ label: sourceName(s, t, found.mics), checked: has(s), onClick: () => pick(s) });
  return {
    mics: [{ heading: t.microphones }, item({ type: "mic", device: null }), ...found.mics.map((m) => item({ type: "mic", device: m.id }))] as Item[],
    computer: [
      { heading: t.computer },
      item({ type: "system" }),
      ...(perApp && found.apps.length ? ["line", { heading: t.apps }, ...found.apps.map((a) => item({ type: "app", pid: a.pid, name: a.name }))] : []),
    ] as Item[],
  };
}

export function sourceName(s: Source, t: Text, mics: Device[] = []): string {
  if (s.type === "mic") return s.device ? (mics.find((m) => m.id === s.device)?.name ?? t.microphone) : t.defaultMic;
  if (s.type === "app") return s.name;
  return s.type === "system" ? t.system : s.path;
}

export const targets = (t: Text): { value: Lang | "auto"; label: string }[] => [
  { value: "auto", label: t.otherLang },
  { value: "en", label: t.english },
  { value: "vi", label: t.vietnamese },
];

export function New() {
  const { t, app, go, run, refresh } = useStore();
  const [kind, setKind] = useState(last.kind);
  const [sources, setSources] = useState(last.sources);
  const [lang, setLang] = useState(last.lang);
  const [title, setTitle] = useState("");
  const [terms, setTerms] = useState("");
  const [target, setTarget] = useState(last.target);
  const found = useSources();
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    last = { kind, sources, lang, target };
  }, [kind, sources, lang, target]);
  if (!app) return null;

  const add = (s: Source) =>
    setSources((now) => [
      // the computer's audio already contains every app: both together would be heard twice
      ...now.filter((x) => !same(x, s) && !(s.type === "app" && x.type === "system") && !(s.type === "system" && x.type === "app")),
      s,
    ]);
  const has = (s: Source) => sources.some((x) => same(x, s));
  const drop = (s: Source) => setSources((now) => now.filter((x) => !same(x, s)));
  const added = sources.filter((s) => !usual.some((u) => same(u, s)));
  const toggle = (s: Source): Item => ({ label: sourceName(s, t, found.mics), checked: has(s), onClick: () => (has(s) ? drop(s) : add(s)) });
  const more: Item[] = [
    ...(found.mics.length ? [{ heading: t.microphones }, ...found.mics.map((m) => toggle({ type: "mic", device: m.id }))] : []),
    ...(app.perApp && found.apps.length ? [{ heading: t.apps }, ...found.apps.map((a) => toggle({ type: "app", pid: a.pid, name: a.name }))] : []),
  ];
  const hint = { mic: t.micHint, system: t.systemHint, app: t.appHint, file: "" };
  const missing = kind === "translate" && !app.translation.ready;

  const start = async () => {
    setBusy(true);
    let id = "";
    const own = terms.split(",").map((s) => s.trim()).filter(Boolean);
    const ok = await run(
      api
        .start({ kind, title, sources, lang: lang === "auto" ? null : lang, target: target === "auto" ? null : target, terms: [...new Set([...own, ...app.settings.terms])] })
        .then((m) => {
          id = m.id;
        }),
    );
    setBusy(false);
    if (ok) {
      go({ name: "recording", id });
      await refresh();
    }
  };

  return (
    <>
      <Toolbar>
        <h1>{t.newRecording}</h1>
      </Toolbar>
      <div className="scroll">
        <div className="form">
          <div className="kind">
            <Segmented label={t.newRecording} value={kind} onChange={setKind}
              options={[{ value: "meeting", label: t.meeting }, { value: "translate", label: t.translate }]} />
            <p>{kind === "meeting" ? t.meetingHint : t.translateHint}</p>
          </div>

          {missing && (
            <Group>
              <Download which="translation" name={t.translationModel} hint={t.translationModelNeed} />
            </Group>
          )}

          <Group title={t.sources}>
            {usual.map((s) => (
              <Row key={s.type} icon={sourceIcon[s.type]} label={sourceName(s, t)} hint={hint[s.type]}>
                <Switch label={sourceName(s, t)} on={has(s)} onChange={(on) => (on ? add(s) : drop(s))} />
              </Row>
            ))}
            {added.map((s) => (
              <Row key={JSON.stringify(s)} icon={sourceIcon[s.type]} label={sourceName(s, t, found.mics)} hint={hint[s.type]}>
                <IconButton icon="minus" label={t.remove} onClick={() => drop(s)} />
              </Row>
            ))}
            {more.length > 0 && (
              <div className="row add">
                <MenuButton checks label={t.addSource} items={() => more} onOpen={found.look} className="btn link">
                  <Icon name="plus" size={15} />
                  {t.addSource}
                </MenuButton>
              </div>
            )}
          </Group>

          <Group title={t.details}>
            <Row label={t.title}>
              <TextField label={t.title} value={title} onChange={setTitle} placeholder={t.titleHint} className="bare" />
            </Row>
            <Row label={t.language}>
              <Select label={t.language} value={lang} onChange={setLang}
                options={[{ value: "auto", label: t.auto }, { value: "vi", label: t.vietnamese }, { value: "en", label: t.english }]} />
            </Row>
            {kind === "translate" && (
              <Row label={t.target}>
                <Select label={t.target} value={target} onChange={setTarget} options={targets(t)} />
              </Row>
            )}
            <Row label={t.terms}>
              <TextField label={t.terms} value={terms} onChange={setTerms} placeholder={t.termsHint} className="bare" />
            </Row>
          </Group>
        </div>
      </div>
      <div className="dock">
        {!sources.length && <p className="dock-note">{t.noSource}</p>}
        <button type="button" className="record" disabled={busy || missing || !sources.length} onClick={() => void start()}>
          {busy ? <Spinner /> : <i />}
          {busy ? t.starting : t.start}
        </button>
      </div>
    </>
  );
}
