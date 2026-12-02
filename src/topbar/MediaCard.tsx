import { useEffect, useRef, useState } from "react";
import {
  EVENTS, mediaCardFit, mediaCardHover, mediaMuteSet, mediaOpenApp, mediaRepeat, mediaSeek, mediaSessionControl, mediaShuffle, mediaTimeline, mediaVolumeGet, mediaVolumeSet, requestState,
  useEvent, type MediaSession, type MediaTimeline,
} from "../lib/ipc";
import { useGlass } from "../lib/useGlass";
import { PICK_KEY, Speaker } from "./MediaCenter";

const mmss = (ms: number) => {
  const s = Math.max(0, Math.round(ms / 1000));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
};

const P = {
  prev: "M19 20L9 12l10-8v16zM5 19V5",
  next: "M5 4l10 8-10 8V4zM19 5v14",
  pause: "M7 5h3v14H7zM14 5h3v14h-3z",
  play: "M8 5v14l11-7z",
};
const Svg = ({ d, size = 18, fill = true }: { d: string; size?: number; fill?: boolean }) => (
  <svg width={size} height={size} viewBox="0 0 24 24" fill={fill ? "currentColor" : "none"} stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden>
    <path d={d} />
  </svg>
);

/** The card that grows out of the bar's now-playing section: the app's own "now playing" screen. */
export function MediaCard() {
  const glass = useGlass();
  const open = useEvent<boolean>(EVENTS.mediaCardOpen, false);
  const list = useEvent<MediaSession[]>(EVENTS.mediaSessions, []);
  const [pick, setPick] = useState<string | null>(() => localStorage.getItem(PICK_KEY));
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const t = setTimeout(() => void requestState(), 300);
    const sync = () => setPick(localStorage.getItem(PICK_KEY));
    window.addEventListener("storage", sync);
    return () => {
      clearTimeout(t);
      window.removeEventListener("storage", sync);
    };
  }, []);
  useEffect(() => {
    if (open) setPick(localStorage.getItem(PICK_KEY));
  }, [open]);
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const ro = new ResizeObserver(() => void mediaCardFit(el.offsetHeight + 24));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const front = list.find((s) => s.id === pick) ?? list.find((s) => s.playing) ?? list[0] ?? null;
  const last = useRef<MediaSession | null>(null);
  if (front) last.current = front;
  const s = front ?? last.current;
  const id = s?.id;

  // Position, shuffle, repeat: read while the card is open.
  const [tl, setTl] = useState<MediaTimeline | null>(null);
  const drag = useRef<number | null>(null);
  const [dragPos, setDragPos] = useState<number | null>(null);
  useEffect(() => {
    if (!open || !id) return;
    let live = true;
    const load = () => void mediaTimeline(id).then((t) => live && setTl(t));
    load();
    const t = setInterval(load, 500);
    return () => {
      live = false;
      clearInterval(t);
    };
  }, [open, id]);
  useEffect(() => setTl(null), [id]);

  // The app's own volume.
  const [vol, setVol] = useState<{ volume: number; muted: boolean } | null>(null);
  const volAt = useRef(0);
  useEffect(() => {
    if (!open || !id) return;
    let live = true;
    const load = () => void mediaVolumeGet(id).then((v) => live && Date.now() - volAt.current > 600 && setVol(v));
    load();
    const t = setInterval(load, 1500);
    return () => {
      live = false;
      clearInterval(t);
    };
  }, [open, id]);
  const slideVol = (v: number) => {
    if (!id) return;
    volAt.current = Date.now();
    setVol({ volume: v, muted: false });
    void mediaVolumeSet(id, v);
    void mediaMuteSet(id, false);
  };
  const toggleMute = () => {
    if (!id || !vol) return;
    volAt.current = Date.now();
    setVol({ ...vol, muted: !vol.muted });
    void mediaMuteSet(id, !vol.muted);
  };

  const choose = (sid: string) => {
    localStorage.setItem(PICK_KEY, sid);
    setPick(sid);
  };

  const dur = tl?.durationMs ?? 0;
  const pos = dragPos ?? tl?.positionMs ?? 0;
  const pct = dur > 0 ? Math.min(100, (pos / dur) * 100) : 0;
  const shownVol = vol?.muted ? 0 : (vol?.volume ?? 0);
  const level = !vol || vol.muted || vol.volume === 0 ? "mute" : vol.volume < 50 ? "low" : "high";

  return (
    <div className={`mx mcard${open ? " in" : ""}${glass}`} onMouseEnter={() => void mediaCardHover("card", true, 0)} onMouseLeave={() => void mediaCardHover("card", false, 0)}>
      {s?.artDataUrl && <img className="mc-bg" src={s.artDataUrl} alt="" draggable={false} />}
      <div ref={box} className="mc-box">
        {list.length > 1 && (
          <div className="mc-apps">
            {list.map((a) => (
              <button key={a.id} className={`mc-app${a.id === s?.id ? " on" : ""}`} onClick={() => choose(a.id)} title={`${a.name}: ${a.title}`}>
                {a.icon ? <img src={a.icon} alt="" draggable={false} /> : <b>{a.name.slice(0, 1)}</b>}
                <span>{a.name}</span>
                {a.playing && <i />}
              </button>
            ))}
          </div>
        )}
        {s && (
          <>
            <div className="mc-art" key={s.artDataUrl ?? s.id}>{s.artDataUrl ? <img src={s.artDataUrl} alt="" draggable={false} /> : <span>♪</span>}</div>
            <div className="mc-meta" key={`${s.id}|${s.title}`}>
              <b title={s.title}>{s.title}</b>
              <span title={s.artist}>{s.artist || s.name}</span>
            </div>
            <div className="mc-seek">
              <span>{mmss(pos)}</span>
              <input
                type="range" min={0} max={Math.max(1, dur)} value={Math.min(pos, Math.max(1, dur))} disabled={!tl?.canSeek}
                style={{ ["--p" as string]: `${pct}%` }}
                onChange={(e) => { drag.current = Number(e.target.value); setDragPos(drag.current); }}
                onPointerUp={() => { if (drag.current != null && id) void mediaSeek(id, drag.current); drag.current = null; setTimeout(() => setDragPos(null), 400); }}
                aria-label="Parça konumu"
              />
              <span>{dur > 0 ? mmss(dur) : "--:--"}</span>
            </div>
            <div className="mc-ctl">
              <button className={`mc-b${tl?.shuffle ? " on" : ""}`} disabled={!tl?.canShuffle} aria-label="Karıştır" title="Karıştır" onClick={() => id && tl && void mediaShuffle(id, !tl.shuffle)}>
                <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden><path d="M16 3h5v5M4 20L21 3M21 16v5h-5M15 15l6 6M4 4l5 5" /></svg>
              </button>
              <button className="mc-b" aria-label="Önceki" onClick={() => id && void mediaSessionControl(id, "prev")}><Svg d={P.prev} /></button>
              <button className="mc-b mc-play" aria-label={s.playing ? "Duraklat" : "Oynat"} onClick={() => id && void mediaSessionControl(id, "toggle")}>
                <span className={s.playing ? "on" : ""}><Svg d={P.pause} size={22} /></span>
                <span className={s.playing ? "" : "on"}><Svg d={P.play} size={22} /></span>
              </button>
              <button className="mc-b" aria-label="Sonraki" onClick={() => id && void mediaSessionControl(id, "next")}><Svg d={P.next} /></button>
              <button className={`mc-b${tl && tl.repeat > 0 ? " on" : ""}`} disabled={!tl?.canRepeat} aria-label="Tekrarla" title={tl?.repeat === 1 ? "Parçayı tekrarla" : tl?.repeat === 2 ? "Listeyi tekrarla" : "Tekrarla"} onClick={() => id && tl && void mediaRepeat(id, (tl.repeat + 1) % 3)}>
                <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden><path d="M17 2l4 4-4 4M3 11V9a3 3 0 0 1 3-3h15M7 22l-4-4 4-4M21 13v2a3 3 0 0 1-3 3H3" />{tl?.repeat === 1 && <path d="M11 10h1v4" />}</svg>
              </button>
            </div>
            <div className="mc-vol">
              <button className={`mc-b${vol?.muted ? " dim" : ""}`} disabled={!vol} aria-label={vol?.muted ? "Sesi aç" : "Sustur"} onClick={toggleMute}><Speaker level={level} /></button>
              <input type="range" min={0} max={100} disabled={!vol} value={shownVol} style={{ ["--p" as string]: `${shownVol}%` }} onChange={(e) => slideVol(Number(e.target.value))} aria-label={`${s.name} sesi`} />
              <span>{vol ? `${shownVol}` : "—"}</span>
            </div>
            <div className="mc-foot">
              <span className="mc-src">{s.icon && <img src={s.icon} alt="" draggable={false} />}{s.name}</span>
              <button className="mc-open" onClick={() => id && void mediaOpenApp(id)}>Uygulamayı aç</button>
            </div>
          </>
        )}
      </div>
    </div>
  );
}
