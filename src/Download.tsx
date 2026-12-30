import { type ModelName, api } from "./api";
import { bytes } from "./i18n";
import { Icon } from "./icons";
import { useStore } from "./store";
import { Button, Progress, Row } from "./ui";

/** One downloadable model: fetch it, watch it arrive, or see that it is there. */
export function Download({ which, name, hint, keep }: { which: ModelName; name: string; hint?: string; /** Without a way to remove it. */ keep?: boolean }) {
  const { t, app, download, run, refresh } = useStore();
  const have = useStore((s) => s.downloads[which]);
  if (!app) return null;
  const m = app[which];
  if (have != null || m.downloading) {
    const n = have ?? 0;
    return (
      <Row stacked label={
        <span className="split">
          <span>{name}</span>
          <span className="num dim">{bytes(n, app.lang)} / {bytes(m.size, app.lang)}</span>
        </span>
      }>
        <div className="download">
          <Progress value={n / m.size} />
          <Button onClick={() => void api.cancelDownload(which)}>{t.cancel}</Button>
        </div>
      </Row>
    );
  }
  if (m.ready) {
    return (
      <Row label={name} hint={`${t.installed} · ${bytes(m.size, app.lang)}`}>
        {keep ? <span className="good-text"><Icon name="check" /></span> : <Button onClick={() => void run(api.removeModel(which)).then(refresh)}>{t.remove}</Button>}
      </Row>
    );
  }
  return (
    <Row label={`${name} · ${bytes(m.size, app.lang)}`} hint={hint}>
      <Button kind="primary" onClick={() => void download(which)}>{t.download}</Button>
    </Row>
  );
}
