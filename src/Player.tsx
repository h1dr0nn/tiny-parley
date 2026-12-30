import { useEffect, useMemo, useRef, useState } from "react";
import { type Opened, api } from "./api";
import { PauseIcon, PlayIcon, Skip } from "./icons";
import { clock } from "./i18n";
import { speakerColor, useStore } from "./store";
import { IconButton, MenuButton } from "./ui";

export interface Playback {
  ready: boolean;
  time: number;
  playing: boolean;
  rate: number;
  seek: (t: number, play?: boolean) => void;
  toggle: () => void;
  setRate: (r: number) => void;
}

/** Plays the recording's file. `folder`: where it is, which changes with the title. */
export function usePlayback(id: string, folder: string | null): Playback {
  const audio = useRef<HTMLAudioElement | null>(null);
  const [ready, setReady] = useState(false);
  const [time, setTime] = useState(0);
  const [playing, setPlaying] = useState(false);
  const [rate, setRate] = useState(1);

  useEffect(() => {
    if (!folder) return;
    let gone = false;
    let frame = 0;
    const a = new Audio();
    a.preload = "metadata";
    audio.current = a;
    const tick = () => {
      setTime(a.currentTime);
      if (!a.paused) frame = requestAnimationFrame(tick);
    };
    a.onplay = () => {
      setPlaying(true);
      frame = requestAnimationFrame(tick);
    };
    a.onpause = () => setPlaying(false);
    a.onseeked = () => setTime(a.currentTime);
    a.onloadedmetadata = () => setReady(true);
    void api.audio(id).then((src) => {
      if (src && !gone) a.src = src;
    });
    return () => {
      gone = true;
      cancelAnimationFrame(frame);
      a.pause();
      a.removeAttribute("src");
      a.load();
      audio.current = null;
      setReady(false);
      setPlaying(false);
    };
  }, [id, folder]);

  return {
    ready,
    time,
    playing,
    rate,
    seek: (t, play) => {
      const a = audio.current;
      if (!a) return;
      a.currentTime = Math.max(0, Math.min(t, a.duration || t));
      setTime(a.currentTime);
      if (play && a.paused) void a.play();
    },
    toggle: () => {
      const a = audio.current;
      if (a) void (a.paused ? a.play() : a.pause());
    },
    setRate: (r) => {
      if (audio.current) audio.current.playbackRate = r;
      setRate(r);
    },
  };
}

/** The whole recording as bars, each in the colour of whoever was speaking. */
function Waveform({ m, time, onSeek }: { m: Opened; time: number; onSeek: (t: number) => void }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [width, setWidth] = useState(0);
  const theme = useStore((s) => s.app?.settings.theme);
  const [scheme, setScheme] = useState(0);
  const [hover, setHover] = useState<number | null>(null);
  const { t } = useStore();
  useEffect(() => {
    const c = canvas.current;
    if (!c) return;
    const o = new ResizeObserver(() => setWidth(c.clientWidth));
    o.observe(c);
    const q = matchMedia("(prefers-color-scheme: dark)");
    const again = () => setScheme((n) => n + 1);
    q.addEventListener("change", again);
    return () => {
      o.disconnect();
      q.removeEventListener("change", again);
    };
  }, []);

  const bars = useMemo(() => {
    const n = Math.floor((width + 2) / 4);
    if (n < 2 || !m.peaks.length) return [];
    let k = 0;
    const segs = m.segments;
    return Array.from({ length: n }, (_, i) => {
      const [a, b] = [Math.floor((i * m.peaks.length) / n), Math.max(Math.floor(((i + 1) * m.peaks.length) / n), Math.floor((i * m.peaks.length) / n) + 1)];
      const at = ((i + 0.5) / n) * m.duration;
      while (k < segs.length - 1 && segs[k].end < at) k++;
      const s = segs[k];
      const who = s && at >= s.start - 0.4 && at <= s.end + 0.4 ? speakerColor(m, s.speaker) : "var(--text-4)";
      return { h: Math.max(...m.peaks.slice(a, b)) / 255, who };
    });
  }, [width, m]);

  useEffect(() => {
    const c = canvas.current;
    const g = c?.getContext("2d");
    if (!c || !g) return;
    const r = window.devicePixelRatio;
    const h = c.clientHeight;
    c.width = width * r;
    c.height = h * r;
    g.scale(r, r);
    const css = getComputedStyle(c);
    const colors = new Map<string, string>();
    const played = (time / (m.duration || 1)) * width;
    bars.forEach((b, i) => {
      if (!colors.has(b.who)) colors.set(b.who, css.getPropertyValue(b.who.slice(4, -1)));
      const size = Math.max(2, b.h * h);
      g.fillStyle = colors.get(b.who) ?? "";
      g.globalAlpha = i * 4 + 1 <= played ? 1 : 0.34;
      g.beginPath();
      g.roundRect(i * 4, (h - size) / 2, 2, size, 1);
      g.fill();
    });
    g.globalAlpha = 1;
    g.fillStyle = css.getPropertyValue("--text");
    g.beginPath();
    g.roundRect(Math.min(Math.max(played - 1, 0), width - 2), 0, 2, h, 1);
    g.fill();
  }, [bars, time, width, m.duration, theme, scheme]);

  const at = (e: React.PointerEvent) => {
    const b = e.currentTarget.getBoundingClientRect();
    return Math.min(1, Math.max(0, (e.clientX - b.left) / b.width)) * m.duration;
  };
  return (
    <div className="wave" role="slider" tabIndex={0} aria-label={t.play} aria-valuemin={0} aria-valuemax={Math.round(m.duration)} aria-valuenow={Math.round(time)}
      aria-valuetext={clock(time)}
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        onSeek(at(e));
      }}
      onPointerMove={(e) => {
        setHover(at(e));
        if (e.buttons & 1) onSeek(at(e));
      }}
      onPointerLeave={() => setHover(null)}
      onKeyDown={(e) => {
        if (e.key === "ArrowLeft") onSeek(time - 5);
        if (e.key === "ArrowRight") onSeek(time + 5);
      }}
    >
      <canvas ref={canvas} />
      {hover != null && <span className="wave-time num" style={{ left: `${(hover / (m.duration || 1)) * 100}%` }}>{clock(hover)}</span>}
    </div>
  );
}

export function Player({ m, p }: { m: Opened; p: Playback }) {
  const { t, app } = useStore();
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.code !== "Space" || (e.target as Element).closest("input, textarea, button, [role=menu], .alert")) return;
      e.preventDefault();
      p.toggle();
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  });
  const speed = (r: number) => `${r.toLocaleString(app?.lang)}×`;
  return (
    <div className="dock">
      <div className="glass player">
        <IconButton icon={<Skip back />} label={t.back15} disabled={!p.ready} onClick={() => p.seek(p.time - 15)} />
        <button type="button" className="play" aria-label={p.playing ? t.pause : t.play} disabled={!p.ready} onClick={p.toggle}>
          {p.playing ? <PauseIcon /> : <PlayIcon />}
        </button>
        <IconButton icon={<Skip />} label={t.forward15} disabled={!p.ready} onClick={() => p.seek(p.time + 15)} />
        <span className="num time">{clock(p.time)}</span>
        <Waveform m={m} time={p.time} onSeek={(x) => p.seek(x)} />
        <span className="num time dim">{clock(m.duration)}</span>
        <MenuButton checks label={t.speed} align="end" className="speed num"
          items={[0.75, 1, 1.25, 1.5, 1.75, 2].map((r) => ({ label: speed(r), checked: r === p.rate, onClick: () => p.setRate(r) }))}>
          {speed(p.rate)}
        </MenuButton>
      </div>
    </div>
  );
}
