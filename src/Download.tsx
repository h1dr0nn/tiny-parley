import { type LocalModel, type ModelName, api, isPhone } from "./api";
import { bytes } from "./i18n";
import { Icon } from "./icons";
import { useStore } from "./store";
import { Button, Parts, Progress, Row } from "./ui";

export const modelNames: Record<ModelName, string> = { translation: "Hy-MT3 1.8B", gemma: "Gemma 4 E2B", qwen: "Qwen3.5 4B" };
/** What can write summaries on this device. A phone has too little memory for the larger one. */
export const summaryModels: LocalModel[] = isPhone ? ["gemma"] : ["gemma", "qwen"];

/** One downloadable model: fetch it, watch it arrive, or see that it is there. */
export function Download({ which, hint, keep }: { which: ModelName; hint?: string; /** Without a way to remove it. */ keep?: boolean }) {
  const { t, app, download, run, refresh } = useStore();
  const name = modelNames[which];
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
      <Row label={name} hint={<Parts of={[t.installed, bytes(m.size, app.lang)]} />}>
        {keep ? <span className="good-text"><Icon name="check" /></span> : <Button onClick={() => void run(api.removeModel(which)).then(refresh)}>{t.remove}</Button>}
      </Row>
    );
  }
  return (
    <Row label={<Parts of={[name, bytes(m.size, app.lang)]} />} hint={hint}>
      <Button kind="primary" onClick={() => void download(which)}>{t.download}</Button>
    </Row>
  );
}
