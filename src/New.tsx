import { useEffect, useState } from "react";
import { Toolbar } from "./Frame";
import { type Device, type Kind, type Lang, type RunningApp, type Source, api, isPhone } from "./api";
import { Download } from "./Download";
import type { IconName } from "./icons";
import type { Text } from "./i18n";
import { useStore } from "./store";
import { Group, IconButton, type Item, MenuButton, Row, Segmented, Select, Spinner, TextField } from "./ui";
import { Icon } from "./icons";

const same = (a: Source, b: Source) =>
  a.type === b.type &&
  (a.type !== "mic" || a.device === (b as typeof a).device) &&
  (a.type !== "app" || a.pid === (b as typeof a).pid);

/** The last choice, kept while the app is open. */
let last: { kind: Kind; sources: Source[]; lang: Lang | "auto" } = {
  kind: "meeting",
  sources: isPhone ? [{ type: "mic", device: null }] : [{ type: "mic", device: null }, { type: "system" }],
  lang: "auto",
};

export function sourceName(s: Source, t: Text, mics: Device[] = []): string {
  if (s.type === "mic") return s.device ? (mics.find((m) => m.id === s.device)?.name ?? t.microphone) : t.defaultMic;
  if (s.type === "app") return s.name;
  return s.type === "system" ? t.system : s.path;
}

export function New() {
  const { t, app, go, run, refresh } = useStore();
  const [kind, setKind] = useState(last.kind);
  const [sources, setSources] = useState(last.sources);
  const [lang, setLang] = useState(last.lang);
  const [title, setTitle] = useState("");
  const [terms, setTerms] = useState("");
  const [found, setFound] = useState<{ mics: Device[]; apps: RunningApp[] }>({ mics: [], apps: [] });
  const [busy, setBusy] = useState(false);

  const look = () => void api.sources().then(setFound).catch(() => {});
  useEffect(look, []);
  useEffect(() => {
    last = { kind, sources, lang };
  }, [kind, sources, lang]);
  if (!app) return null;

  const add = (s: Source) =>
    setSources((now) => [
      // the computer's audio already contains every app: both together would be heard twice
      ...now.filter((x) => !same(x, s) && !(s.type === "app" && x.type === "system") && !(s.type === "system" && x.type === "app")),
      s,
    ]);
  const has = (s: Source) => sources.some((x) => same(x, s));
  const items = (): Item[] => {
    const mics: Source[] = [{ type: "mic", device: null }, ...found.mics.map((m): Source => ({ type: "mic", device: m.id }))];
    return [
      { heading: t.microphones },
      ...mics.map((s): Item => ({ label: sourceName(s, t, found.mics), checked: has(s), onClick: () => add(s) })),
      "line",
      { heading: t.computer },
      { label: t.system, checked: has({ type: "system" }), onClick: () => add({ type: "system" }) },
      ...(app.perApp && found.apps.length
        ? (["line", { heading: t.apps }] as Item[]).concat(
            found.apps.map((a): Item => {
              const s: Source = { type: "app", pid: a.pid, name: a.name };
              return { label: a.name, checked: has(s), onClick: () => add(s) };
            }),
          )
        : []),
    ];
  };
  const icon: Record<Source["type"], IconName> = { mic: "mic", system: "computer", app: "app", file: "doc" };
  const hint = { mic: t.micHint, system: t.systemHint, app: t.appHint, file: "" };
  const missing = kind === "translate" && !app.translation.ready;

  const start = async () => {
    setBusy(true);
    let id = "";
    const own = terms.split(",").map((s) => s.trim()).filter(Boolean);
    const ok = await run(
      api
        .start({ kind, title, sources, lang: lang === "auto" ? null : lang, terms: [...new Set([...own, ...app.settings.terms])] })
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
            {sources.map((s) => (
              <Row key={JSON.stringify(s)} icon={icon[s.type]} label={sourceName(s, t, found.mics)} hint={hint[s.type]}>
                <IconButton icon="minus" label={t.remove} onClick={() => setSources(sources.filter((x) => x !== s))} />
              </Row>
            ))}
            <div className="row add">
              <MenuButton checks label={t.addSource} items={items} onOpen={look} className="btn link">
                <Icon name="plus" size={15} />
                {t.addSource}
              </MenuButton>
            </div>
          </Group>

          <Group title={t.details}>
            <Row label={t.title}>
              <TextField label={t.title} value={title} onChange={setTitle} placeholder={t.titleHint} className="bare" />
            </Row>
            <Row label={t.language}>
              <Select label={t.language} value={lang} onChange={setLang}
                options={[{ value: "auto", label: t.auto }, { value: "vi", label: t.vietnamese }, { value: "en", label: t.english }]} />
            </Row>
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
