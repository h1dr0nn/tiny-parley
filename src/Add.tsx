import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import { api, isPhone } from "./api";
import { Toolbar } from "./Frame";
import { Icon } from "./icons";
import { Details, KindPicker, fileName, useOptions } from "./New";
import { fileKinds, useStore } from "./store";
import { Group, IconButton, Row, Spinner } from "./ui";

/** A recording made with something else: the file goes through the same steps as one made here. */
export function Add() {
  const { t, files, addFiles, go, run, refresh } = useStore();
  const o = useOptions();
  const [busy, setBusy] = useState<"choosing" | "adding" | null>(null);
  const leave = (path: string) => useStore.setState((s) => ({ files: s.files.filter((f) => f !== path) }));

  const choose = async () => {
    setBusy("choosing");
    await run(
      (async () => {
        const picked = isPhone ? await api.pick() : await open({ multiple: true, filters: [{ name: t.mediaFiles, extensions: fileKinds }] });
        addFiles(picked ?? []);
      })(),
    );
    setBusy(null);
  };

  const add = async () => {
    setBusy("adding");
    useStore.setState({ notice: null });
    let first = "";
    for (const path of files) {
      const title = files.length > 1 ? "" : o.chosen.title;
      // what cannot be read stays in the list, with the reason on screen
      const ok = await run(api.importFile({ ...o.chosen, title, path }).then((m) => { first ||= m.id; }));
      if (ok) leave(path);
      else break;
    }
    setBusy(null);
    if (!first) return;
    if (!useStore.getState().files.length) go({ name: "recording", id: first });
    await refresh();
  };

  return (
    <>
      <Toolbar>
        <h1>{t.addRecording}</h1>
      </Toolbar>
      <div className="scroll">
        <div className="form">
          <KindPicker o={o} label={t.addRecording} />
          {files.length ? (
            <Group title={t.files}>
              {files.map((f) => (
                <Row key={f} icon="doc" label={<span className="file-name">{fileName(f)}</span>}>
                  <IconButton icon="minus" label={t.remove} onClick={() => leave(f)} />
                </Row>
              ))}
              <div className="row add">
                <button type="button" className="btn link" disabled={busy != null} onClick={() => void choose()}>
                  <Icon name="plus" size={15} />
                  {t.addMore}
                </button>
              </div>
            </Group>
          ) : (
            <button type="button" className="drop-zone" disabled={busy != null} onClick={() => void choose()}>
              {busy ? <Spinner /> : <Icon name="import" size={30} />}
              <b>{t.dropTitle}</b>
              <small>{t.dropHint}</small>
              <span className="btn">{t.chooseFiles}</span>
            </button>
          )}
          <Details o={o} untitled={files.length > 1} />
        </div>
      </div>
      <div className="dock">
        <button type="button" className="record add" disabled={busy != null || o.missing || !files.length} onClick={() => void add()}>
          {busy === "adding" ? <Spinner /> : <Icon name="waves" size={19} />}
          {t.addStart}
        </button>
      </div>
    </>
  );
}

/** Files can be dropped anywhere in the window. */
export function Drop() {
  const { t, addFiles } = useStore();
  const [over, setOver] = useState(false);
  useEffect(() => {
    const off = getCurrentWebview().onDragDropEvent(({ payload: p }) => {
      if (p.type === "enter") setOver(p.paths.length > 0);
      else if (p.type === "leave") setOver(false);
      else if (p.type === "drop") {
        setOver(false);
        if (!p.paths.length) return;
        useStore.setState({ settings: null });
        addFiles(p.paths);
      }
    });
    return () => void off.then((f) => f());
  }, [addFiles]);
  return (
    <div className="drop-over" data-on={over || undefined} aria-hidden={!over}>
      <div><Icon name="import" size={34} /><b>{t.dropNow}</b></div>
    </div>
  );
}
