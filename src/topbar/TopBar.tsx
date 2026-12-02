import { useEffect, useRef } from "react";
import { EVENTS, openNotifications, requestState, useEvent, type AppEntry } from "../lib/ipc";
import { formatClock } from "../lib/clock";
import { useSensors } from "../widgets/Rings";
import { useNow } from "../widgets/Clock";

const speed = (b: number) => (b >= 1e6 ? `${(b / 1e6).toFixed(1)} MB/s` : b >= 1e3 ? `${Math.round(b / 1e3)} KB/s` : `${Math.round(b)} B/s`);
const hot = (t: number) => (t >= 85 ? "#f87171" : t >= 70 ? "#fbbf24" : "#34d399");

/** Small progress ring. */
function Mini({ pct, color }: { pct: number; color: string }) {
  const c = 2 * Math.PI * 7;
  return (
    <svg width="18" height="18" viewBox="0 0 18 18" aria-hidden>
      <circle cx="9" cy="9" r="7" fill="none" stroke="currentColor" strokeOpacity="0.2" strokeWidth="2.4" />
      <circle cx="9" cy="9" r="7" fill="none" stroke={color} strokeWidth="2.4" strokeLinecap="round" strokeDasharray={`${(c * Math.min(100, Math.max(0, pct))) / 100} ${c}`} transform="rotate(-90 9 9)" />
    </svg>
  );
}

/** Right side: network speed, CPU and GPU (temperature, load ring), RAM ring, clock. */
function Stats() {
  const s = useSensors();
  const now = useNow();
  const { time, date } = formatClock(now);
  const ram = s.ram.total > 0 ? (s.ram.used / s.ram.total) * 100 : 0;
  const chip = (name: string, c: { load?: number | null; temp?: number | null }) => (
    <span className="tb-stat" title={`${name} ${c.load != null ? Math.round(c.load) + "%" : ""}`}>
      <em>{name}</em>
      {c.temp != null && <b style={{ color: hot(c.temp) }}>{Math.round(c.temp)}°</b>}
      <Mini pct={c.load ?? 0} color="#7aa2ff" />
    </span>
  );
  return (
    <div className="tb-right">
      <span className="tb-net" title="İnternet hızı">
        <span>↓ {speed(s.down ?? 0)}</span>
        <span>↑ {speed(s.up ?? 0)}</span>
      </span>
      {chip("CPU", s.cpu)}
      {chip("GPU", s.gpu)}
      <span className="tb-stat" title={`RAM ${(s.ram.used / 1024 ** 3).toFixed(1)} / ${(s.ram.total / 1024 ** 3).toFixed(0)} GB`}>
        <em>RAM</em>
        <Mini pct={ram} color="#34d399" />
      </span>
      <span className="tb-clock" onClick={() => void openNotifications()}>
        {date} {time}
      </span>
    </div>
  );
}

/** The top bar window. Left: icon and name of the app in front (the last one stays while none is, e.g. on the desktop). */
export function TopBar() {
  const apps = useEvent<AppEntry[]>(EVENTS.apps, []);
  const last = useRef<AppEntry | null>(null);
  const front = apps.find((a) => a.focused);
  if (front) last.current = front;
  useEffect(() => {
    const t = setTimeout(() => void requestState(), 300); // the app list was sent before this page was listening
    return () => clearTimeout(t);
  }, []);
  const a = last.current;
  return (
    <div className="topbar">
      {a && (
        <div className="tb-app" key={a.id}>
          {a.iconDataUrl && <img src={a.iconDataUrl} width={16} height={16} alt="" draggable={false} />}
          <b>{a.name}</b>
        </div>
      )}
      <Stats />
    </div>
  );
}
