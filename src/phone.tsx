/** Pages and behaviour that only the phone version has. */
import { onBackButtonPress } from "@tauri-apps/api/app";
import { useEffect, useRef, useState } from "react";
import { type Kind, type Opened, api, isPhone } from "./api";
import { Entries, Search } from "./Sidebar";
import { home, useStore } from "./store";
import { Doc } from "./Summary";
import { Icon } from "./icons";
import { IconButton, type Item, LinkRow, MenuList, Modal, Popover, Segmented } from "./ui";
import { Downloads } from "./Downloads";

/** The first page: every recording, and the way to a new one within reach of a thumb. */
export function List() {
  const { t, go, filter } = useStore();
  return (
    <>
      <header className="toolbar">
        <h1>Tiny Parley</h1>
        <span className="grow" />
        <Downloads />
        <IconButton icon="import" label={t.addRecording} onClick={() => go({ name: "add" })} />
        <IconButton icon="gear" label={t.settings} onClick={() => useStore.setState({ settings: "general" })} />
      </header>
      <div className="scroll list">
        <Search />
        <Segmented<Kind | "all"> label={t.search} value={filter ?? "all"} onChange={(v) => useStore.setState({ filter: v === "all" ? null : v })}
          options={[{ value: "all", label: t.all }, { value: "meeting", label: t.meetings }, { value: "translate", label: t.translations }]} />
        <Entries />
      </div>
      <div className="dock">
        <button type="button" className="record" onClick={() => go({ name: "new" })}><Icon name="plus" size={20} />{t.newRecording}</button>
      </div>
    </>
  );
}

/** Formats, and whether the file goes to another app or into a folder. */
export function Send({ m }: { m: Opened }) {
  const { t, run, tell } = useStore();
  const button = useRef<HTMLSpanElement>(null);
  const [open, setOpen] = useState(false);
  const [to, setTo] = useState<"share" | "save">("share");
  const file = (label: string, ext: string, what: "transcript" | "summary" | "audio", title: string): Item => ({
    label,
    hint: ext,
    onClick: () =>
      void run(
        api.send(m.id, what, `${m.title.replace(/[<>:"/\\|?*]/g, " ")} - ${title}.${ext}`, to === "share").then((done) => {
          if (done && to === "save") tell(t.exported);
        }),
      ),
  });
  const items: Item[] = [
    ...(m.summary ? [{ heading: t.exportSummary }, file("Word", "docx", "summary", t.exportSummary), file("Markdown", "md", "summary", t.exportSummary)] : []),
    ...(m.segments.length
      ? [{ heading: t.exportTranscript }, ...[["Word", "docx"], ["Markdown", "md"], ["Text", "txt"], ["SubRip", "srt"]].map(([label, ext]) => file(label, ext, "transcript", t.exportTranscript))]
      : []),
    { heading: t.exportAudio },
    file("AAC", "m4a", "audio", t.exportAudio),
  ];
  return (
    <span ref={button}>
      <IconButton icon="share" label={t.exportMenu} onClick={() => setOpen(true)} />
      {open && (
        <Popover anchor={button} className="send" onClose={() => setOpen(false)}>
          <Segmented label={t.exportMenu} value={to} onChange={setTo} options={[{ value: "share", label: t.shareFile }, { value: "save", label: t.saveFile }]} />
          <MenuList items={items} onClose={() => setOpen(false)} quiet />
        </Popover>
      )}
    </span>
  );
}

export function Licenses() {
  const t = useStore((s) => s.t);
  const [text, setText] = useState("");
  return (
    <>
      <LinkRow label={t.licenses} icon="forward" onClick={() => void api.licenses().then(setText)} />
      {text && (
        <Modal label={t.licenses} className="licenses" onClose={() => setText("")}>
          <header>
            <h3>{t.licenses}</h3>
            <IconButton icon="close" label={t.close} onClick={() => setText("")} />
          </header>
          <div><Doc text={text} onSeek={() => {}} /></div>
        </Modal>
      )}
    </>
  );
}

/** Closes what is on top, then the page, then puts the app away. A recording goes on in all of these. */
function back() {
  const s = useStore.getState();
  const licenses = document.querySelector<HTMLElement>(".licenses .icon-btn");
  if (s.ask) useStore.setState({ ask: null });
  else if (licenses) licenses.click();
  else if (document.querySelector(".popover")) document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
  else if (s.settings) useStore.setState({ settings: null });
  else if (s.page.name !== home.name) s.go(home);
  else if (s.query) s.find("");
  else void api.leave();
}

function place(insets: string) {
  const v = insets.split(",");
  if (v.length !== 4) return;
  ["left", "top", "right", "bottom"].forEach((side, i) => document.documentElement.style.setProperty(`--${side}`, `${v[i]}px`));
}

export function usePhone() {
  const app = useStore((s) => s.app);
  useEffect(() => {
    if (!isPhone) return;
    (window as { setInsets?: (v: string) => void }).setInsets = place;
    void api.insets().then(place);
    const off = onBackButtonPress(back);
    return () => void off.then((l) => l.unregister());
  }, []);
  const [theme, lang] = [app?.settings.theme, app?.lang];
  useEffect(() => {
    if (!isPhone || !lang) return;
    const q = matchMedia("(prefers-color-scheme: dark)");
    const tell = () => void api.look(theme === "auto" ? (q.matches ? "dark" : "light") : theme === "dark" ? "dark" : "light", lang);
    tell();
    q.addEventListener("change", tell);
    return () => q.removeEventListener("change", tell);
  }, [theme, lang]);
}
