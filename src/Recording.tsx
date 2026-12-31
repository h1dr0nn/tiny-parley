import { save } from "@tauri-apps/plugin-dialog";
import { useEffect, useMemo, useRef, useState } from "react";
import { type Opened, type Source, api, isPhone } from "./api";
import { Toolbar } from "./Frame";
import { Icon, PauseIcon } from "./icons";
import { clock, explain, length } from "./i18n";
import { same, sourceIcon, sourceItems, sourceName, targets, useSources } from "./New";
import { Player, usePlayback } from "./Player";
import { Send } from "./phone";
import { type Live, askTrash, speakerName, useStore } from "./store";
import { Rewrite, Summary } from "./Summary";
import { Follow, SpeakerChip, Split, Transcript } from "./Transcript";
import { Button, Empty, type Item, MenuButton, Parts, Segmented, Spinner } from "./ui";

/** The title in the toolbar, changed in place. */
function Title({ m }: { m: Opened }) {
  const { t, run, reload } = useStore();
  const [text, setText] = useState<string | null>(null);
  const shown = text ?? m.title;
  return (
    <span className="title">
      <span className="title-size" aria-hidden="true">{shown || " "}</span>
      <input value={shown} aria-label={t.title} spellCheck={false} onChange={(e) => setText(e.target.value)}
        onBlur={() => {
          if (text != null && text.trim() && text !== m.title) void run(api.setTitle(m.id, text)).then(reload).then(() => setText(null));
          else setText(null);
        }}
        onKeyDown={(e) => {
          if (e.key === "Enter") e.currentTarget.blur();
          if (e.key === "Escape") {
            setText(null);
            e.stopPropagation();
          }
        }}
      />
    </span>
  );
}

function Meter({ history, lost }: { history: number[]; lost: boolean }) {
  const n = 28;
  const shown = [...Array<number>(Math.max(0, n - history.length)).fill(0), ...history.slice(-n)];
  return (
    <span className="meter" data-lost={lost || undefined}>
      {shown.map((v, i) => <i key={i} style={{ transform: `scaleY(${Math.max(0.08, v)})` }} />)}
    </span>
  );
}

function LiveBar({ m, live }: { m: Opened; live: Live | undefined }) {
  const { t, run } = useStore();
  const [stopping, setStopping] = useState(false);
  const paused = live?.paused ?? false;
  return (
    <div className="dock">
      <div className="glass live-bar">
        <span className="elapsed num" data-paused={paused || undefined}><i />{clock(live?.elapsed ?? 0)}</span>
        <div className="tracks">
          {m.sources.map((s, i) => (
            <span key={i} className="track">
              <Meter history={live?.history[i] ?? []} lost={!!live?.lost[i]} />
              <small>{m.off.includes(i) ? t.off : live?.lost[i] ? t.lost : sourceName(s, t)}</small>
            </span>
          ))}
        </div>
        <button type="button" className="round" aria-label={paused ? t.resume : t.pause} onClick={() => void run(api.pause(m.id, !paused))}>
          {paused ? <span className="rec-dot" /> : <PauseIcon size={18} />}
        </button>
        <button type="button" className="stop" disabled={stopping} onClick={() => { setStopping(true); void run(api.stop(m.id)); }}>
          <i />{t.stop}
        </button>
      </div>
    </div>
  );
}

/** Changes what is listened to and the language of the translation without stopping. */
function Quick({ m }: { m: Opened }) {
  const { t, app, run, reload } = useStore();
  const found = useSources();
  const [busy, setBusy] = useState<number | null>(null);
  const change = (track: number, s: Source | null) => {
    setBusy(track);
    void run(api.setSource(m.id, track, s)).then(reload).then(() => setBusy(null));
  };
  return (
    <div className="quick">
      {m.sources.map((s, i) => {
        const off = m.off.includes(i);
        const mic = s.type === "mic" || (s.type === "file" && s.mic);
        const items = (): Item[] => {
          const all = sourceItems(t, !!app?.perApp, found, (x) => !off && same(x, s), (x) => change(i, x));
          return [...(mic ? all.mics : all.computer), "line", { label: t.off, checked: off, onClick: () => change(i, off ? s : null) }];
        };
        return (
          <MenuButton key={i} checks className="quick-btn" label={mic ? t.microphone : t.computer} items={items} onOpen={found.look} disabled={busy != null}>
            {busy === i ? <Spinner /> : <Icon name={sourceIcon[s.type]} size={16} />}
            <span className="grow" data-off={off || undefined}>{off ? t.off : sourceName(s, t, found.mics)}</span>
            <Icon name="chevrons" size={13} />
          </MenuButton>
        );
      })}
      <span className="grow" />
      {m.kind === "translate" && (
        <MenuButton checks align="end" className="quick-btn" label={t.target}
          items={targets(t).map((x) => ({ label: x.label, checked: (m.target ?? "auto") === x.value, onClick: () => void run(api.setTarget(m.id, x.value === "auto" ? null : x.value)).then(reload) }))}>
          <Icon name="translate" size={16} />
          <span className="grow">{targets(t).find((x) => x.value === (m.target ?? "auto"))?.label}</span>
          <Icon name="chevrons" size={13} />
        </MenuButton>
      )}
    </div>
  );
}

const Loading = () => <><Toolbar /><div className="scroll center"><Spinner /></div></>;

function Running({ m }: { m: Opened }) {
  const { t, run } = useStore();
  const live = useStore((s) => s.live[m.id]);
  const [leaving, setLeaving] = useState(false);
  const added = m.sources[0]?.type === "import";
  const recording = m.status === "recording";
  const empty = !m.segments.length && !Object.keys(live?.partial ?? {}).length;
  const panes = recording && m.kind === "translate";
  return (
    <>
      <Toolbar>
        <Title m={m} />
        <span className="grow" data-tauri-drag-region />
        <span className="chips">{m.speakers.map((s) => <SpeakerChip key={s.key} m={m} id={s.key} />)}</span>
      </Toolbar>
      {panes ? (
        <div className="split-view">
          <div className="page"><Quick m={m} /></div>
          <Split m={m} live={live} empty={empty ? <Empty icon="waves" title={live?.paused ? t.paused : t.listening} text={t.listeningHint} /> : undefined} />
        </div>
      ) : <Follow on={recording}>
        <div className="page">
          {recording && <Quick m={m} />}
          {!recording && (
            <div className="working">
              <Spinner />
              <span className="grow">
                {t.steps[live?.step ?? (added ? "listen" : "speakers")]}{live?.done != null ? <span className="num dim"> {Math.round(live.done * 100)}%</span> : "…"}
                <small>{added ? t.addedHint : t.processingHint}</small>
              </span>
              {added && <Button disabled={leaving} onClick={() => { setLeaving(true); void run(api.cancelImport(m.id)).then((ok) => ok || setLeaving(false)); }}>{t.cancel}</Button>}
            </div>
          )}
          {!empty && <Transcript m={m} live={recording ? live : undefined} />}
          {empty && recording && <Empty icon="waves" title={live?.paused ? t.paused : t.listening} text={t.listeningHint} />}
        </div>
      </Follow>}
      {recording && <LiveBar m={m} live={live} />}
    </>
  );
}

function Finished({ m }: { m: Opened }) {
  const { t, app, run, tell } = useStore();
  const writing = useStore((s) => m.writing || s.drafts[m.id] != null);
  const [tab, setTab] = useState<"summary" | "transcript">(m.summary || writing || app?.canSummarize ? "summary" : "transcript");
  const [edit, setEdit] = useState(false);
  const [rewrite, setRewrite] = useState(false);
  const more = useRef<HTMLSpanElement>(null);
  const player = usePlayback(m.id, m.folder);
  const seek = (x: number) => player.seek(x, true);

  const talk = useMemo(() => {
    const by = new Map<string, number>();
    for (const s of m.segments) if (s.speaker) by.set(s.speaker, (by.get(s.speaker) ?? 0) + s.end - s.start);
    const all = [...by.values()].reduce((a, b) => a + b, 0) || 1;
    return new Map([...by].map(([k, v]) => [k, v / all]));
  }, [m.segments]);

  const put = async (what: "transcript" | "summary" | "audio", ext: string) => {
    const label = { transcript: t.exportTranscript, summary: t.exportSummary, audio: t.exportAudio }[what];
    const path = await save({ defaultPath: `${m.title.replace(/[<>:"/\\|?*]/g, " ")} - ${label}.${ext}`, filters: [{ name: ext.toUpperCase(), extensions: [ext] }] });
    if (path && (await run(api.export(m.id, what, path)))) tell(t.exported);
  };
  const exports: Item[] = [
    ...(m.summary
      ? ([
          { heading: t.exportSummary },
          { label: "Word", hint: "docx", onClick: () => void put("summary", "docx") },
          { label: "Markdown", hint: "md", onClick: () => void put("summary", "md") },
          "line",
        ] as Item[])
      : []),
    ...(m.segments.length
      ? ([
          { heading: t.exportTranscript },
          ...[["Word", "docx"], ["Markdown", "md"], ["Text", "txt"], ["SubRip", "srt"]].map(([label, ext]) => ({ label, hint: ext, onClick: () => void put("transcript", ext) })),
          "line",
        ] as Item[])
      : []),
    { label: t.exportAudio, hint: "m4a", onClick: () => void api.audio(m.id).then((p) => put("audio", p?.split(".").pop() ?? "m4a")) },
  ];
  const copy = () => {
    const text = tab === "summary" && m.summary ? m.summary : m.segments.map((s) => `[${clock(s.start)}] ${speakerName(m, s.speaker, t)}: ${s.text}${s.translation ? `\n${s.translation}` : ""}`).join("\n");
    void run(navigator.clipboard.writeText(text)).then((ok) => ok && tell(t.copied));
  };
  const actions: Item[] = [
    ...(tab === "summary" && m.summary && !writing ? ([{ label: t.editSummary, icon: "pencil", onClick: () => setEdit(true) }] as Item[]) : []),
    ...(app?.canSummarize && m.segments.length && !writing
      ? ([{ label: m.summary ? t.rewriteMenu : t.writeSummary, icon: "refresh", onClick: () => { setTab("summary"); setEdit(false); setRewrite(true); } }] as Item[])
      : []),
    { label: t.copy, icon: "copy", onClick: copy },
    ...(isPhone ? [] : ([{ label: t.openFolder, icon: "folder", onClick: () => void run(api.reveal(m.id)) }] as Item[])),
    "line",
    {
      label: t.trash,
      icon: "trash",
      danger: true,
      disabled: writing,
      onClick: () => askTrash(m.id),
    },
  ];

  const facts = [
    new Date(m.started).toLocaleDateString(app?.lang, { weekday: "long", day: "numeric", month: "long", year: "numeric" }),
    new Date(m.started).toLocaleTimeString(app?.lang, { hour: "2-digit", minute: "2-digit", hour12: false }),
    length(m.duration, t),
  ];
  const head = (
    <>
      <div className="facts">
        <Parts of={facts} />
        <span className="chips">{m.speakers.map((s) => <SpeakerChip key={s.key} m={m} id={s.key} share={talk.get(s.key)} />)}</span>
      </div>
      {m.problem && <p className="problem"><Icon name="warning" size={16} />{explain(m.problem, t)}</p>}
    </>
  );
  return (
    <>
      <Toolbar>
        <Title m={m} />
        <span className="tools" ref={more}><MenuButton icon="more" label={t.more} items={actions} /></span>
        {rewrite && <Rewrite m={m} anchor={more} onClose={() => setRewrite(false)} />}
        <span className="grow" data-tauri-drag-region />
        <Segmented label={t.transcript} value={tab} onChange={(v) => { setTab(v); setEdit(false); }}
          options={[{ value: "summary", label: t.summary }, { value: "transcript", label: t.transcript }]} />
        {isPhone ? <Send m={m} /> : <MenuButton icon="share" label={t.exportMenu} items={exports} align="end" />}
      </Toolbar>
      {tab === "transcript" && m.kind === "translate" && m.segments.length ? (
        <div className="split-view" key={tab}>
          <Split m={m} time={player.time} onSeek={seek} head={head} />
        </div>
      ) : <div className="scroll" key={tab}>
        <div className="page">
          {head}
          {tab === "summary" ? (
            <Summary m={m} onSeek={seek} edit={edit} setEdit={setEdit} />
          ) : m.segments.length ? (
            <Transcript m={m} time={player.time} onSeek={seek} />
          ) : (
            <Empty icon="mic" title={t.noSpeech} text={t.noSpeechHint} />
          )}
        </div>
      </div>}
      <Player m={m} p={player} />
    </>
  );
}

export function Recording({ id }: { id: string }) {
  const m = useStore((s) => s.open);
  const { reload } = useStore();
  useEffect(() => void reload(), [id, reload]);
  if (!m || m.id !== id) return <Loading />;
  return m.status === "ready" ? <Finished m={m} /> : <Running m={m} />;
}
