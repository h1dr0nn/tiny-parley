import { type ReactNode, memo, useEffect, useRef, useState } from "react";
import { type Lang, type Opened, type Segment, api, isPhone } from "./api";
import { Icon } from "./icons";
import { clock } from "./i18n";
import { type Live, speakerColor, speakerName, useStore } from "./store";
import { Button, IconButton, type Item, MenuButton, Popover, TextArea, TextField } from "./ui";

/** Rename a person, or merge two voices that are the same person. */
export function SpeakerChip({ m, id, share }: { m: Opened; id: string; share?: number }) {
  const { t, run, reload } = useStore();
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLButtonElement>(null);
  const s = m.speakers.find((x) => x.key === id);
  const [name, setName] = useState("");
  const others = m.speakers.filter((x) => x.key !== id);
  const save = async () => {
    if (name.trim() !== (s?.name ?? "")) {
      await run(api.nameSpeaker(m.id, id, name));
      await reload();
    }
  };
  return (
    <>
      <button ref={ref} type="button" className="chip" aria-haspopup="dialog" aria-expanded={open}
        onClick={() => {
          setName(s?.name ?? "");
          setOpen(!open);
        }}
      >
        <i className="dot" style={{ background: speakerColor(m, id) }} />
        {speakerName(m, id, t)}
        {share != null && <span className="num dim">{Math.round(share * 100)}%</span>}
      </button>
      {open && (
        <Popover anchor={ref} className="speaker-edit" onClose={() => { void save(); setOpen(false); }}>
          <TextField autoFocus label={t.name} value={name} onChange={setName} placeholder={speakerName({ speakers: m.speakers.map((x) => ({ ...x, name: null })) }, id, t)}
            onDone={() => { void save(); }} />
          {m.status === "ready" && others.length > 0 && (
            <>
              <div className="menu-heading">{t.mergeInto}</div>
              <div className="menu">
                {others.map((o) => (
                  <button key={o.key} type="button"
                    onClick={() => {
                      setOpen(false);
                      void run(api.mergeSpeakers(m.id, id, o.key)).then(reload);
                    }}
                  >
                    <i className="dot" style={{ background: speakerColor(m, o.key) }} />
                    <span className="grow">{speakerName(m, o.key, t)}</span>
                  </button>
                ))}
              </div>
            </>
          )}
        </Popover>
      )}
    </>
  );
}

function Editor({ m, s, onClose }: { m: Opened; s: Segment; onClose: () => void }) {
  const { t, run, reload } = useStore();
  const [text, setText] = useState(s.text);
  const [tr, setTr] = useState(s.translation ?? "");
  const rows = Math.min(8, Math.max(2, Math.ceil(s.text.length / 70)));
  return (
    <div className="seg-edit">
      <TextArea autoFocus label={t.original} rows={rows} value={text} onChange={setText} />
      {m.kind === "translate" && <TextArea label={t.translated} rows={rows} value={tr} onChange={setTr} />}
      <div className="seg-edit-actions">
        <Button onClick={onClose}>{t.cancel}</Button>
        <Button kind="primary" onClick={() => void run(api.editSegment(m.id, s.id, text, tr || null)).then(async (ok) => {
            if (!ok) return;
            await reload();
            onClose();
          })}>{t.save}</Button>
      </div>
    </div>
  );
}

/** The language something said in `lang` is translated to; null when it needs none. */
const into = (m: Opened, lang: Lang): Lang | null => (m.target ? (m.target === lang ? null : m.target) : lang === "vi" ? "en" : "vi");

const Line = memo(function Line({ m, s, on, onSeek }: { m: Opened; s: Segment; on: boolean; onSeek?: (t: number) => void }) {
  const { t, run, reload } = useStore();
  const [edit, setEdit] = useState(false);
  if (edit) return <Editor m={m} s={s} onClose={() => setEdit(false)} />;
  const who = (): Item[] => [
    { heading: t.saidBy },
    ...m.speakers.map((x): Item => ({
      label: speakerName(m, x.key, t),
      color: speakerColor(m, x.key),
      checked: x.key === s.speaker,
      onClick: () => void run(api.moveSegment(m.id, s.id, x.key)).then(reload),
    })),
    "line",
    { label: t.newSpeaker, icon: "plus", onClick: () => void run(api.moveSegment(m.id, s.id, null)).then(reload) },
  ];
  return (
    <div className="line" data-on={on || undefined}>
      <p lang={s.lang} onClick={onSeek && (() => !window.getSelection()?.toString() && onSeek(s.start))}>{s.text}</p>
      {isPhone && s.translation && <p lang={into(m, s.lang) ?? undefined} className="tr">{s.translation}</p>}
      {m.status === "ready" && isPhone && (
        <span className="line-actions">
          <MenuButton icon="more" label={t.more} items={() => [
            ...(onSeek ? [{ label: t.playFrom, icon: "waves" as const, onClick: () => onSeek(s.start) }] : []),
            { label: t.edit, icon: "pencil", onClick: () => setEdit(true) },
            "line",
            ...who(),
          ]} />
        </span>
      )}
      {m.status === "ready" && !isPhone && (
        <span className="line-actions">
          <MenuButton icon="people" label={t.saidBy} items={who} align="end" />
          <IconButton icon="pencil" label={t.edit} onClick={() => setEdit(true)} />
        </span>
      )}
    </div>
  );
});

/** The whole conversation in one language, as plain text. What was not translated stays as it was said. */
function InLang({ m, live, lang, current, onSeek }: { m: Opened; live?: Live; lang: Lang; current?: number; onSeek?: (t: number) => void }) {
  const text = (s: { lang: Lang; text: string; translation?: string }) =>
    s.lang === lang ? s.text : s.translation || (into(m, s.lang) === lang && m.status === "recording" ? "…" : s.text);
  return (
    <div className="plain">
      {m.segments.map((s) => (
        <p key={s.id} data-on={s.id === current || undefined} onClick={onSeek && (() => !window.getSelection()?.toString() && onSeek(s.start))}>{text(s)}</p>
      ))}
      {Object.entries(live?.partial ?? {}).map(([track, p]) => <p key={`p${track}`} className="partial">{text(p)}</p>)}
    </div>
  );
}

/** A translated conversation: as it was said on the left, the chosen language, or both, in full on the right. */
export function Split({ m, live, time, onSeek, head, empty }: {
  m: Opened; live?: Live; time?: number; onSeek?: (t: number) => void; head?: ReactNode; empty?: ReactNode;
}) {
  const { t } = useStore();
  const shown: Lang[] = m.target ? [m.target] : ["en", "vi"];
  const current = spoken(m, time);
  const on = m.status === "recording";
  return (
    <div className="panes" data-live={on || undefined}>
      <section className="pane talk" aria-label={t.original}>
        <Follow on={on}><div className="page">{head}{empty ?? <Transcript m={m} live={live} time={time} onSeek={onSeek} />}</div></Follow>
      </section>
      <div className="langs">
        {shown.map((lang) => (
          <section key={lang} className="pane" aria-label={lang === "en" ? t.english : t.vietnamese}>
            <h2>{lang === "en" ? t.english : t.vietnamese}</h2>
            <div className="pane-body">
              <Follow on={on}><div className="page"><InLang m={m} live={live} lang={lang} current={current} onSeek={onSeek} /></div></Follow>
            </div>
          </section>
        ))}
      </div>
    </div>
  );
}

/** The sentence that is playing. */
const spoken = (m: Opened, time?: number) =>
  time == null || time === 0 ? undefined : m.segments.findLast((s) => s.start <= time + 0.05 && time <= s.end + 0.6)?.id;

/** One block per turn: consecutive sentences by the same person. */
function turns(segments: Segment[]): Segment[][] {
  const blocks: Segment[][] = [];
  for (const s of segments) {
    const b = blocks.at(-1);
    if (b && b[0].speaker === s.speaker && s.start - b[b.length - 1].end < 30) b.push(s);
    else blocks.push([s]);
  }
  return blocks;
}

export function Transcript({ m, time, onSeek, live, tail }: { m: Opened; time?: number; onSeek?: (t: number) => void; live?: Live; tail?: ReactNode }) {
  const { t } = useStore();
  const blocks = turns(m.segments);
  const current = spoken(m, time);
  const partial = Object.entries(live?.partial ?? {});
  return (
    <div className="transcript">
      {blocks.map((b) => (
        <section key={b[0].id}>
          <header>
            {/* a file is written down first, and nobody is known until then */}
            {(m.status !== "processing" || b[0].speaker) && <span className="who" style={{ color: speakerColor(m, b[0].speaker) }}>{speakerName(m, b[0].speaker, t)}</span>}
            {onSeek ? (
              <button type="button" className="stamp num" onClick={() => onSeek(b[0].start)}>{clock(b[0].start)}</button>
            ) : (
              <span className="stamp num">{clock(b[0].start)}</span>
            )}
          </header>
          <div>{b.map((s) => <Line key={s.id} m={m} s={s} on={s.id === current} onSeek={onSeek} />)}</div>
        </section>
      ))}
      {partial.map(([track, p]) => (
        <section key={`p${track}`} className="partial">
          <div className="line">
            <p lang={p.lang}>{p.text}</p>
          </div>
        </section>
      ))}
      {tail}
    </div>
  );
}

/** Keeps the newest line in view until the reader scrolls up. */
export function Follow({ children, on }: { children: ReactNode; on: boolean }) {
  const box = useRef<HTMLDivElement>(null);
  const [stuck, setStuck] = useState(true);
  const stuckRef = useRef(true);
  const top = useRef(0);
  /** Until when a movement is the reader's own, and whether they hold the scroll bar. */
  const hand = useRef({ until: 0, held: false });
  const moved = () => {
    hand.current.until = performance.now() + 400;
  };
  useEffect(() => {
    const b = box.current;
    if (!b || !on) return;
    const down = () => {
      if (stuckRef.current) b.scrollTop = b.scrollHeight;
    };
    down();
    const o = new ResizeObserver(down);
    if (b.firstElementChild) o.observe(b.firstElementChild);
    o.observe(b);
    return () => o.disconnect();
  }, [on]);
  const { t } = useStore();
  return (
    <>
      <div className="scroll" ref={box} onWheel={moved} onTouchMove={moved} onKeyDown={moved}
        onPointerDown={() => { hand.current.held = true; }}
        onPointerUp={() => { hand.current.held = false; }}
        onPointerMove={(e) => { hand.current.held = e.buttons > 0; }}
        onScroll={(e) => {
          const b = e.currentTarget;
          // Only the reader moving up lets go. A long sentence arrives all at once, and live text can also shrink.
          const up = b.scrollTop < top.current - 1 && (hand.current.held || performance.now() < hand.current.until);
          top.current = b.scrollTop;
          if (b.scrollHeight - b.scrollTop - b.clientHeight < 60) stuckRef.current = true;
          else if (up) stuckRef.current = false;
          setStuck(stuckRef.current);
        }}
      >
        {children}
      </div>
      {on && !stuck && (
        <button type="button" className="glass to-end" aria-label={t.listening}
          onClick={() => {
            stuckRef.current = true;
            setStuck(true);
            box.current?.scrollTo({ top: box.current.scrollHeight, behavior: "smooth" });
          }}>
          <Icon name="chevron" />
        </button>
      )}
    </>
  );
}
