import { useEffect, useRef, useState } from "react";
import { EVENTS, mediaCardHover, mediaMuteSet, mediaSessionControl, mediaVolumeGet, mediaVolumeSet, requestState, useEvent, type MediaSession } from "../lib/ipc";

export const PICK_KEY = "aterya.media.pick";
const PICK = PICK_KEY;

const Icon = ({ d, fill }: { d: string; fill?: boolean }) => (
  <svg width="15" height="15" viewBox="0 0 24 24" fill={fill ? "currentColor" : "none"} stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden>
    <path d={d} />
  </svg>
);

export function Speaker({ level }: { level: "mute" | "low" | "high" }) {
  return (
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden>
      <path d="M11 5L6 9H3v6h3l5 4V5z" fill="currentColor" />
      {level === "mute" ? <path d="M16 9l5 6M21 9l-5 6" /> : <path d="M15.5 9.5a4 4 0 0 1 0 5" />}
      {level === "high" && <path d="M18.5 7a8 8 0 0 1 0 10" />}
    </svg>
  );
}

/** The middle of the top bar: what plays now. Several apps can play at once; one is in front, the others are chips to pick from. */
export function MediaCenter() {
  const list = useEvent<MediaSession[]>(EVENTS.mediaSessions, []);
  const [pick, setPick] = useState<string | null>(() => localStorage.getItem(PICK));
  useEffect(() => {
    const t = setTimeout(() => void requestState(), 300);
    const sync = () => setPick(localStorage.getItem(PICK));
    window.addEventListener("storage", sync); // the card can pick too
    return () => {
      clearTimeout(t);
      window.removeEventListener("storage", sync);
    };
  }, []);
  const root = useRef<HTMLDivElement>(null);
  // The one the user picked (while it is still there), else one that plays, else the first.
  const found = list.find((s) => s.id === pick) ?? list.find((s) => s.playing) ?? list[0];
  // Kept after the last one goes, so the section can fade out with its content instead of blanking first.
  const last = useRef<MediaSession | null>(null);
  if (found) last.current = found;
  const front = found ?? last.current;
  const choose = (id: string) => {
    const next = id === pick ? null : id; // the front one again hands the choice back to "whatever plays"
    setPick(next);
    if (next) localStorage.setItem(PICK, next);
    else localStorage.removeItem(PICK);
  };

  // The volume of the front app's own audio session.
  const [vol, setVol] = useState<{ volume: number; muted: boolean } | null>(null);
  const id = front?.id;
  const sent = useRef({ at: 0, timer: 0, last: 0 });
  const hover = useRef(false);
  useEffect(() => {
    if (!id) return;
    let live = true;
    const load = () => void mediaVolumeGet(id).then((v) => live && Date.now() - sent.current.at > 500 && setVol(v));
    setVol(null);
    load();
    const t = setInterval(() => hover.current && load(), 1500);
    return () => {
      live = false;
      clearInterval(t);
    };
  }, [id]);
  const slide = (v: number) => {
    if (!id) return;
    const s = sent.current;
    setVol({ volume: v, muted: false });
    s.at = Date.now();
    s.last = v;
    if (s.timer) return;
    s.timer = window.setTimeout(() => {
      s.timer = 0;
      void mediaVolumeSet(id, s.last);
      void mediaMuteSet(id, false);
    }, 50);
  };
  const toggleMute = () => {
    if (!id || !vol) return;
    sent.current.at = Date.now();
    setVol({ ...vol, muted: !vol.muted });
    void mediaMuteSet(id, !vol.muted);
  };

  if (!front) return null;
  const level = !vol || vol.muted || vol.volume === 0 ? "mute" : vol.volume < 50 ? "low" : "high";
  const shownVol = vol?.muted ? 0 : (vol?.volume ?? 0);
  return (
    <div
      ref={root}
      className={`tb-media${found ? "" : " off"}`}
      onMouseEnter={() => {
        hover.current = true;
        const r = root.current!.getBoundingClientRect();
        void mediaCardHover("bar", true, r.left + r.width / 2);
      }}
      onMouseLeave={() => {
        hover.current = false;
        void mediaCardHover("bar", false, 0);
      }}
    >
      {list.length > 1 && (
        <div className="tbm-chips">
          {list.map((s) => (
            <button key={s.id} className={`tbm-chip${s.id === front.id ? " on" : ""}${s.playing ? " live" : ""}`} title={`${s.name}: ${s.title}`} onClick={() => choose(s.id)}>
              {s.icon ? <img src={s.icon} alt="" draggable={false} /> : <span>{s.name.slice(0, 1)}</span>}
              <i />
            </button>
          ))}
        </div>
      )}
      <div className="tbm-pill">
        {front.artDataUrl ? <img key={front.artDataUrl} className="tbm-art" src={front.artDataUrl} alt="" draggable={false} /> : <div key={front.id} className="tbm-art" />}
        <div className="tbm-text" key={`${front.id}|${front.title}`} title={front.artist ? `${front.title} · ${front.artist}` : front.title}>
          <span className="tbm-title">{front.title}</span>
          <span className="tbm-artist">{front.artist || front.name}</span>
        </div>
        <div className="tbm-ctl">
          <button className="tbm-btn" aria-label="Önceki" onClick={() => void mediaSessionControl(front.id, "prev")}>
            <Icon d="M19 20L9 12l10-8v16zM5 19V5" fill />
          </button>
          <button className="tbm-btn tbm-play" aria-label={front.playing ? "Duraklat" : "Oynat"} onClick={() => void mediaSessionControl(front.id, "toggle")}>
            <span className={front.playing ? "on" : ""}>
              <Icon d="M7 5h3v14H7zM14 5h3v14h-3z" fill />
            </span>
            <span className={front.playing ? "" : "on"}>
              <Icon d="M8 5v14l11-7z" fill />
            </span>
          </button>
          <button className="tbm-btn" aria-label="Sonraki" onClick={() => void mediaSessionControl(front.id, "next")}>
            <Icon d="M5 4l10 8-10 8V4zM19 5v14" fill />
          </button>
        </div>
        {vol && (
          <div className="tbm-vol" onWheel={(e) => slide(Math.max(0, Math.min(100, (vol.muted ? 0 : vol.volume) + (e.deltaY < 0 ? 5 : -5))))}>
            <button className={`tbm-btn${vol.muted ? " muted" : ""}`} aria-label={vol.muted ? "Sesi aç" : "Sustur"} title={`${front.name}: ${vol.muted ? "sessiz" : `%${vol.volume}`}`} onClick={toggleMute}>
              <Speaker level={level} />
            </button>
            <div className="tbm-slide">
              <input type="range" min={0} max={100} value={shownVol} style={{ ["--p" as string]: `${shownVol}%` }} onChange={(e) => slide(Number(e.target.value))} aria-label={`${front.name} sesi`} />
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
