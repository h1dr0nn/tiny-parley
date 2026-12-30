import { useState } from "react";
import { type ModelName, isPhone } from "./api";
import { Download } from "./Download";
import { Icon, type IconName } from "./icons";
import { useStore } from "./store";
import { Button, Group, Modal } from "./ui";

/** Shown once, when the app is opened for the first time: what it does, then the models it needs. */
export function Welcome() {
  const { t, app, downloads, download, save } = useStore();
  const [page, setPage] = useState<1 | 2>(1);
  if (!app || app.settings.welcomed) return null;

  // a phone has too little memory for the model that writes summaries
  const wanted: ModelName[] = isPhone ? ["translation"] : ["translation", "summary"];
  const coming = (m: ModelName) => downloads[m] != null || app[m].downloading;
  const missing = wanted.filter((m) => !app[m].ready && !coming(m));
  const begin = () => {
    // the model is of no use until it is chosen
    const local = !app.settings.provider && !isPhone && (app.summary.ready || coming("summary"));
    void save({ welcomed: true, ...(local && { provider: "local" }) });
  };
  const points: [IconName, string, string, string][] = [
    ["people", "var(--orange)", t.welcomeMeeting, t.welcomeMeetingText],
    ["translate", "var(--green)", t.welcomeTranslate, t.welcomeTranslateText],
    ["mic", "var(--blue)", t.welcomePrivate, t.welcomePrivateText],
  ];
  return (
    // only its buttons close it: a stray click must not skip the models
    <Modal label={page === 1 ? t.welcome : t.getModels} className="welcome" onClose={() => {}}>
      <div className="welcome-page" key={page}>
        {page === 1 ? (
          <>
            <span className="app-icon" />
            <h2>{t.welcome}</h2>
            <ul>
              {points.map(([icon, color, title, text]) => (
                <li key={title}>
                  <span style={{ color }}><Icon name={icon} size={26} /></span>
                  <div><strong>{title}</strong><p>{text}</p></div>
                </li>
              ))}
            </ul>
          </>
        ) : (
          <>
            <h2>{t.getModels}</h2>
            <p>{t.getModelsText}</p>
            <Group>
              <Download keep which="translation" name="Hy-MT3 1.8B" hint={t.forTranslating} />
              {!isPhone && <Download keep which="summary" name="Qwen3.5 4B" hint={t.summaryModelNeed} />}
            </Group>
            <p className="welcome-note">{wanted.some(coming) && t.getModelsRunning}</p>
          </>
        )}
      </div>
      <footer>
        {page === 1 ? (
          <Button big kind="primary" onClick={() => setPage(2)}>{t.next}</Button>
        ) : missing.length ? (
          <>
            <Button big onClick={begin}>{missing.length === wanted.length ? t.later : t.begin}</Button>
            <Button big kind="primary" onClick={() => missing.forEach((m) => void download(m))}>{wanted.length > 1 ? t.downloadAll : t.download}</Button>
          </>
        ) : (
          <Button big kind="primary" onClick={begin}>{t.begin}</Button>
        )}
      </footer>
    </Modal>
  );
}
