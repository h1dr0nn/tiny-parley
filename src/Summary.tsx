import { type ReactNode, useMemo, useRef, useState } from "react";
import { type Lang, type Opened, api } from "./api";
import { type Text, clock } from "./i18n";
import { type Block, type Inline, parse } from "./markdown";
import { useStore } from "./store";
import { Button, Empty, Popover, Select, Spinner, TextArea } from "./ui";

export function Doc({ text, onSeek }: { text: string; onSeek: (t: number) => void }) {
  const blocks = useMemo(() => parse(text), [text]);
  const inl = (x: Inline[]): ReactNode =>
    x.map((i, n) => {
      switch (i.t) {
        case "b": return <strong key={n}>{i.s}</strong>;
        case "i": return <em key={n}>{i.s}</em>;
        case "code": return <code key={n}>{i.s}</code>;
        case "time": return <button key={n} type="button" className="at num" onClick={() => onSeek(i.at)}>{clock(i.at)}</button>;
        default: return i.s;
      }
    });
  const draw = (b: Block, n: number): ReactNode => {
    switch (b.t) {
      case "h": return b.level <= 2 ? <h2 key={n}>{inl(b.text)}</h2> : <h3 key={n}>{inl(b.text)}</h3>;
      case "p": return <p key={n}>{inl(b.text)}</p>;
      case "list": {
        const items = b.items.map((it, k) => <li key={k}>{inl(it.text)}{it.children.map(draw)}</li>);
        return b.ordered ? <ol key={n}>{items}</ol> : <ul key={n}>{items}</ul>;
      }
      case "table":
        return (
          <table key={n}>
            <thead><tr>{b.head.map((c, k) => <th key={k}>{inl(c)}</th>)}</tr></thead>
            <tbody>{b.rows.map((r, k) => <tr key={k}>{r.map((c, j) => <td key={j}>{inl(c)}</td>)}</tr>)}</tbody>
          </table>
        );
    }
  };
  return <article className="doc">{blocks.map(draw)}</article>;
}

function templates(t: Text) {
  return Object.entries(t.templates).map(([value, label]) => ({ value, label }));
}

/** Options for writing it again, under the button that opened them. */
export function Rewrite({ m, anchor, onClose }: { m: Opened; anchor: React.RefObject<HTMLElement | null>; onClose: () => void }) {
  const { t, run, app } = useStore();
  const [template, setTemplate] = useState(m.template ?? "");
  const [lang, setLang] = useState<Lang | "auto">(app?.settings.summaryLang ?? "auto");
  const [extra, setExtra] = useState("");
  return (
    <Popover anchor={anchor} onClose={onClose} align="end" className="rewrite">
      <div className="pair"><span>{t.template}</span><Select label={t.template} value={template} options={templates(t)} onChange={setTemplate} /></div>
      <div className="pair">
        <span>{t.summaryLang}</span>
        <Select label={t.summaryLang} value={lang} onChange={setLang} options={[{ value: "auto", label: t.sameAsSpoken }, { value: "vi", label: t.vietnamese }, { value: "en", label: t.english }]} />
      </div>
      <TextArea label={t.extra} rows={3} value={extra} onChange={setExtra} placeholder={t.extraHint} />
      <div className="seg-edit-actions">
        <Button kind="primary" onClick={() => { onClose(); void run(api.summarize(m.id, template, extra, lang === "auto" ? null : lang)); }}>{m.summary ? t.rewrite : t.writeSummary}</Button>
      </div>
    </Popover>
  );
}

export function Summary({ m, onSeek, edit, setEdit }: { m: Opened; onSeek: (t: number) => void; edit: boolean; setEdit: (on: boolean) => void }) {
  const { t, app, run, reload } = useStore();
  const draft = useStore((s) => s.drafts[m.id]);
  const [text, setText] = useState("");
  const [options, setOptions] = useState(false);
  const started = useRef(false);
  const write = useRef<HTMLDivElement>(null);

  if (edit) {
    if (!started.current) {
      started.current = true;
      setText(m.summary ?? "");
    }
    return (
      <div className="summary-edit">
        <TextArea autoFocus label={t.editSummary} rows={24} value={text} onChange={setText} />
        <div className="seg-edit-actions">
          <Button onClick={() => setEdit(false)}>{t.cancel}</Button>
          <Button kind="primary" onClick={() => void run(api.editSummary(m.id, text)).then(async (ok) => {
              if (!ok) return;
              await reload();
              setEdit(false);
            })}>{t.save}</Button>
        </div>
      </div>
    );
  }
  started.current = false;

  if (m.writing || draft != null) {
    const body = (draft ?? "").replace(/^\s*(```\w*\s*)?#\s.*(\n|$)/, "");
    return (
      <>
        <div className="working">
          <Spinner />
          <span className="grow">{body ? t.writing : t.reading}…</span>
          <Button onClick={() => void api.cancelSummary(m.id)}>{t.cancel}</Button>
        </div>
        {body && <Doc text={body} onSeek={onSeek} />}
      </>
    );
  }
  if (m.summary) return <Doc text={m.summary} onSeek={onSeek} />;
  if (!m.segments.length) return <Empty icon="mic" title={t.noSpeech} text={t.noSpeechHint} />;
  if (!app?.canSummarize) {
    return (
      <Empty icon="doc" title={t.needModel} text={t.needModelHint}>
        <Button big kind="primary" onClick={() => useStore.setState({ settings: "models" })}>{t.chooseModel}</Button>
      </Empty>
    );
  }
  return (
    <Empty icon="doc" title={t.noSummary} text={t.noSummaryHint}>
      <div ref={write}>
        <Button big kind="primary" onClick={() => setOptions(!options)}>{t.writeSummary}</Button>
      </div>
      {options && <Rewrite m={m} anchor={write} onClose={() => setOptions(false)} />}
    </Empty>
  );
}
