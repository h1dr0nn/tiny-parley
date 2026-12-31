import { open } from "@tauri-apps/plugin-dialog";
import { type ReactNode, useEffect, useState } from "react";
import { type Lang, type Provider, type Settings as Saved, type Theme, api, isPhone } from "./api";
import { Download, modelNames, summaryModels } from "./Download";
import { bytes, explain } from "./i18n";
import { Icon, type IconName } from "./icons";
import { modelName, writesText } from "./models";
import { Licenses } from "./phone";
import { type SettingsTab, useStore } from "./store";
import { Button, Group, IconButton, LinkRow, Modal, Parts, Progress, Row, Segmented, Select, Spinner, Switch, TextArea, TextField } from "./ui";

function useDraft(value: string, save: (v: string) => void): [string, (v: string) => void, () => void] {
  const [text, setText] = useState(value);
  useEffect(() => setText(value), [value]);
  return [text, setText, () => text !== value && save(text)];
}

/** The transcript's text, in pixels: usual size and range. */
export const TEXT_SIZE = 16;
const [SMALLEST, LARGEST] = [12, 32];

export function ThemePicker({ labels }: { labels?: boolean }) {
  const { t, app, save } = useStore();
  const option = (value: Theme, label: string, icon: IconName) => ({ value, title: label, label: labels ? label : <Icon name={icon} size={16} /> });
  return (
    <Segmented<Theme> label={t.appearance} value={app?.settings.theme ?? "auto"} onChange={(theme) => void save({ theme })}
      options={[option("auto", t.systemLang, "auto"), option("light", t.light, "sun"), option("dark", t.dark, "moon")]} />
  );
}

export function TextSize() {
  const { t, app, save } = useStore();
  const size = app?.settings.textSize || TEXT_SIZE;
  return (
    <span className="stepper">
      <IconButton icon="minus" label={t.smaller} disabled={size <= SMALLEST} onClick={() => void save({ textSize: size - 1 })} />
      <span className="num">{size}</span>
      <IconButton icon="plus" label={t.larger} disabled={size >= LARGEST} onClick={() => void save({ textSize: size + 1 })} />
    </span>
  );
}

function General({ s }: { s: Saved }) {
  const { t, app, save, run } = useStore();
  const [terms, setTerms, doneTerms] = useDraft(s.terms.join(", "), (v) => void save({ terms: v.split(",").map((x) => x.trim()).filter(Boolean) }));
  const pick = async () => {
    const folder = await open({ directory: true, defaultPath: app?.folder });
    if (folder) await save({ folder });
  };
  return (
    <>
      <Group>
        <Row label={t.interfaceLang}>
          <Select label={t.interfaceLang} value={app?.lang ?? "en"} onChange={(ui) => void save({ ui })}
            options={[{ value: "en", label: "English" }, { value: "vi", label: "Tiếng Việt" }]} />
        </Row>
        <Row label={t.appearance}>
          <ThemePicker labels />
        </Row>
        <Row label={t.textSize} hint={t.textSizeHint}>
          <TextSize />
        </Row>
      </Group>
      {!isPhone && (
        <Group>
          <Row label={t.folder} hint={<span className="path">{app?.folder}</span>}>
            <Button onClick={() => void run(api.reveal(null))}>{t.openFolder}</Button>
            <Button onClick={() => void pick()}>{t.change}</Button>
          </Row>
        </Group>
      )}
      <Group title={t.commonTerms} hint={t.commonTermsHint}>
        <div className="row stacked"><TextArea label={t.commonTerms} rows={3} value={terms} onChange={setTerms} onDone={doneTerms} placeholder={t.termsHint} /></div>
      </Group>
    </>
  );
}

/** There is no Claude Code on a phone. */
const providers: Provider[] = isPhone ? ["local", "anthropic", "openai", "gemini", "custom"] : ["local", "anthropic", "openai", "gemini", "claudecode", "custom"];
const cloud: Provider[] = ["anthropic", "openai", "gemini"];

function Models({ s }: { s: Saved }) {
  const { t, app, save, run, refresh } = useStore();
  const p = s.provider;
  const [key, setKey] = useState("");
  const [models, setModels] = useState<string[]>([]);
  const [test, setTest] = useState<{ state: "idle" | "busy" | "ok" | "signing" } | { state: "bad"; why: string }>({ state: "idle" });
  const [url, setUrl, doneUrl] = useDraft(s.baseUrl, (baseUrl) => void save({ baseUrl: baseUrl.trim() }));
  const [extra, setExtra, doneExtra] = useDraft(s.instructions, (instructions) => void save({ instructions }));
  const saved = !!p && !!app?.keys.includes(p);

  useEffect(() => {
    setModels([]);
    setKey("");
    setTest({ state: "idle" });
    if (!p || p === "local" || (cloud.includes(p) && !saved) || (p === "custom" && !s.baseUrl)) return;
    let gone = false;
    api.listModels(p, s.baseUrl).then((m) => !gone && setModels(m)).catch((e) => !gone && setTest({ state: "bad", why: explain(e, useStore.getState().t) }));
    return () => {
      gone = true;
    };
  }, [p, saved, s.baseUrl]);

  if (!app) return null;
  const names: Record<Provider, string> = { local: t.local, anthropic: "Claude", openai: "OpenAI", gemini: "Gemini", claudecode: t.claudeCode, custom: t.custom };
  const hint = !p ? t.aiHint : p === "local" ? t.localHint : p === "claudecode" ? (app.claudeCode ? t.claudeCodeHint : t.claudeCodeMissing) : p === "custom" ? t.customHint : t.cloudHint;
  const saveKey = async () => {
    if (!p || !key.trim()) return;
    if (await run(api.setKey(p, key))) await refresh();
    setKey("");
  };
  const tryIt = async () => {
    setTest({ state: "busy" });
    try {
      await api.testModel();
      setTest({ state: "ok" });
    } catch (e) {
      setTest({ state: "bad", why: explain(e, t) });
    }
  };
  const signIn = async () => {
    setTest({ state: "signing" });
    try {
      await api.claudeLogin();
      await tryIt();
    } catch (e) {
      setTest({ state: "bad", why: explain(e, t) });
    }
  };
  const signedOut = test.state === "bad" && test.why === t.errors.login;
  const model = p ? (s.models[p] ?? "") : "";
  const offered = [...new Set([...(model ? [model] : []), ...models.filter(writesText)])];
  return (
    <>
      <div className="beside">
        <Group title={t.forSpeech}><Row label="TinyASR" hint={t.builtIn} /></Group>
        <Group title={t.forSpeakers}><Row label="pyannote community-1" hint={t.builtIn} /></Group>
      </div>
      <Group title={t.forTranslation}><Download which="translation" hint={t.translationModelNeed} /></Group>
      <Group title={t.forSummary} hint={hint}>
        <Row label={t.provider}>
          <Select label={t.provider} value={p ?? ""} placeholder={t.none} onChange={(v) => void save({ provider: (v || null) as Provider | null })}
            options={providers.map((v) => ({ value: v as string, label: names[v] }))} />
        </Row>
        {p === "local" && summaryModels.length > 1 && summaryModels.some((m) => app[m].ready) && (
          <Row label={t.model}>
            <Select label={t.model} value={app.localModel} onChange={(m) => void save({ models: { ...s.models, local: m } }).then(refresh)}
              options={summaryModels.map((m) => ({ value: m, label: modelNames[m], ...(!app[m].ready && { hint: t.notDownloaded, disabled: true }) }))} />
          </Row>
        )}
        {p === "local" && summaryModels.map((m) => <Download key={m} which={m} />)}
        {p === "custom" && (
          <Row label={t.address}>
            <TextField className="wide" label={t.address} value={url} onChange={setUrl} onDone={doneUrl} placeholder="http://localhost:11434/v1" />
          </Row>
        )}
        {p && (cloud.includes(p) || p === "custom") && (
          <Row label={t.apiKey} hint={saved ? t.keySaved : undefined}>
            {saved ? (
              <Button onClick={() => void run(api.setKey(p, "")).then(refresh)}>{t.remove}</Button>
            ) : (
              <>
                <TextField secret className="wide" label={t.apiKey} value={key} onChange={setKey} onDone={() => void saveKey()} placeholder={t.keyPaste} />
                {p !== "custom" && <Button onClick={() => void run(api.openLink(p))}>{t.getKey}</Button>}
              </>
            )}
          </Row>
        )}
        {p && p !== "local" && (
          <Row label={t.model}>
            <Select label={t.model} value={model} placeholder={t.pickModel} onChange={(m) => void save({ models: { ...s.models, [p]: m } })}
              options={offered.map((m) => ({ value: m, label: modelName(m) }))} />
          </Row>
        )}
        {p && p !== "local" && app.canSummarize && (
          <Row label={test.state === "bad" ? <span className="bad-text">{test.why}</span> : test.state === "ok" ? <span className="good-text">{t.works}</span> : test.state === "busy" ? t.testing : test.state === "signing" ? t.signingIn : ""}>
            {test.state === "busy" || test.state === "signing" ? <Spinner /> : signedOut ? <Button kind="primary" onClick={() => void signIn()}>{t.signIn}</Button> : <Button onClick={() => void tryIt()}>{t.test}</Button>}
          </Row>
        )}
        {p && p !== "local" && !app.canSummarize && test.state === "bad" && <Row label={<span className="bad-text">{test.why}</span>} />}
      </Group>
      <Group>
        <Row label={t.autoSummary}><Switch label={t.autoSummary} on={!s.manualSummary} onChange={(on) => void save({ manualSummary: !on })} /></Row>
        <Row label={t.summaryLang}>
          <Select label={t.summaryLang} value={s.summaryLang ?? "auto"} onChange={(v) => void save({ summaryLang: v === "auto" ? null : (v as Lang) })}
            options={[{ value: "auto", label: t.sameAsSpoken }, { value: "vi", label: t.vietnamese }, { value: "en", label: t.english }]} />
        </Row>
      </Group>
      <Group title={t.instructions}>
        <div className="row stacked"><TextArea label={t.instructions} rows={3} value={extra} onChange={setExtra} onDone={doneExtra} placeholder={t.instructionsHint} /></div>
      </Group>
    </>
  );
}

const tabs: { tab: SettingsTab; icon: IconName; color: string }[] = [
  { tab: "general", icon: "gear", color: "var(--text-2)" },
  { tab: "models", icon: "chip", color: "var(--blue)" },
  { tab: "about", icon: "waves", color: "var(--red)" },
];

function Updates({ version }: { version: string }) {
  const { t, app, save, run, update: u, checkUpdate, installUpdate } = useStore();
  if (!app) return null;
  const loading = u.state === "found" && u.have != null;
  const status = u.state === "found" ? t.updateFound(u.found.version) : u.state === "none" ? t.upToDate : u.state === "checking" ? t.checking : u.state === "failed" ? u.why : `${t.version} ${version}`;
  return (
    <Group title={t.updates}>
      <Row label={t.autoUpdates} hint={t.autoUpdatesHint}>
        <Switch label={t.autoUpdates} on={!app.settings.manualUpdates} onChange={(on) => void save({ manualUpdates: !on })} />
      </Row>
      {loading ? (
        <Row stacked label={
          <span className="split">
            <span>{u.have === u.found.size ? t.installing : t.updateLoading(u.found.version)}</span>
            <span className="num dim">{bytes(u.have ?? 0, app.lang)} / {bytes(u.found.size, app.lang)}</span>
          </span>
        }>
          <div className="download">
            <Progress value={u.have === u.found.size ? null : (u.have ?? 0) / u.found.size} />
            <Button disabled={u.have === u.found.size} onClick={() => void api.cancelUpdate()}>{t.cancel}</Button>
          </div>
        </Row>
      ) : (
        <Row label={status}>
          {u.state === "checking" && <Spinner />}
          {u.state === "found" && !isPhone && <Button onClick={() => void run(api.openUpdate())}>{t.whatsNew}</Button>}
          {u.state === "found" ? (
            <Button kind="primary" onClick={() => (isPhone ? void run(api.openUpdate()) : void installUpdate())}>{isPhone ? t.download : t.updateNow}</Button>
          ) : (
            u.state !== "checking" && <Button onClick={() => void checkUpdate()}>{t.checkNow}</Button>
          )}
        </Row>
      )}
    </Group>
  );
}

function About({ version }: { version: string }) {
  const { t, run } = useStore();
  const web = (link: string) => () => void run(api.openLink(link));
  const parts = [
    [t.speechRecognition, "TinyASR"],
    [t.speakerLabels, "pyannote community-1"],
    [t.partTranslation, modelNames.translation],
    [t.partSummaries, summaryModels.map((m) => modelNames[m]).join(", ")],
  ];
  return (
    <div className="about">
      <div className="app-head">
        <span className="app-icon" />
        <div>
          <h2>Tiny Parley</h2>
          <p>{t.version} {version}</p>
          <small><Parts of={["© 2026 h1dr0n", t.license]} /></small>
        </div>
      </div>
      <Updates version={version} />
      <Group title={t.onDevice} hint={t.onDeviceHint}>
        {parts.map(([label, value]) => <Row key={label} label={label}><span className="value">{value}</span></Row>)}
      </Group>
      <Group>
        <LinkRow label={t.sourceCode} onClick={web("source")} />
        <LinkRow label={t.reportProblem} onClick={web("issues")} />
        {isPhone ? <Licenses /> : <LinkRow label={t.licenses} onClick={web("licenses")} />}
      </Group>
    </div>
  );
}

export function Settings() {
  const { t, app, settings: tab, update } = useStore();
  const names: Record<SettingsTab, string> = { general: t.general, models: t.models, about: t.about };
  const go = (settings: SettingsTab | null) => useStore.setState({ settings });
  if (!app || !tab) return null;
  const s = app.settings;
  const pages: Record<SettingsTab, ReactNode> = {
    general: <General s={s} />,
    models: <Models s={s} />,
    about: <About version={app.version} />,
  };
  return (
    <Modal label={t.settings} className="settings" onClose={() => go(null)}>
      <nav>
        <h2>{t.settings}</h2>
        {tabs.map((x) => (
          <button key={x.tab} type="button" className="side-row" aria-current={x.tab === tab || undefined} onClick={() => go(x.tab)}>
            <span className="filter-icon" style={{ color: x.color }}><Icon name={x.icon} size={17} /></span>
            {names[x.tab]}
            {x.tab === "about" && update.state === "found" && <span className="dot" />}
          </button>
        ))}
      </nav>
      <section>
        <header>
          <h3>{names[tab]}</h3>
          <IconButton icon="close" label={t.close} onClick={() => go(null)} />
        </header>
        <div className="settings-page" key={tab}>{pages[tab]}</div>
      </section>
    </Modal>
  );
}
