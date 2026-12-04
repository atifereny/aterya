import { useEffect, useRef, useState } from "react";
import { EVENTS, batteryGet, ccHover, hoverClose, searchToggle, setAnchor, panelHover, prayerHover, requestState, useEvent, useSettings, type AppEntry, type Battery, type WidgetId } from "../lib/ipc";
import { applyLook } from "../lib/look";
import { MediaCenter } from "./MediaCenter";
import { WIDGET_INFO } from "../lib/widgets";
import { formatClock } from "../lib/clock";
import { useSensors } from "../widgets/Rings";
import { useNow } from "../widgets/Clock";

const speed = (b: number) => (b >= 1e6 ? `${(b / 1e6).toFixed(1)} MB/s` : b >= 1e3 ? `${Math.round(b / 1e3)} KB/s` : `${Math.round(b)} B/s`);
const hot = (t: number) => (t >= 85 ? "#f87171" : t >= 70 ? "#fbbf24" : "#34d399");

const STATS: WidgetId[] = ["cpuring", "gpuring", "memory"];

/** The search button: a magnifier; the card opens on a click (Alt+Space does the same). */
function SearchButton() {
  return (
    <span className="tb-cc tb-search" aria-label="Ara" onClick={() => void searchToggle()}>
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.3" strokeLinecap="round" strokeLinejoin="round" aria-hidden>
        <circle cx="11" cy="11" r="7" />
        <path d="M20 20l-3.6-3.6" />
      </svg>
    </span>
  );
}

/** The control center button: two toggles, like macOS. The card opens while the pointer rests on it. */
function CcButton() {
  const ref = useRef<HTMLSpanElement>(null);
  return (
    <span
      ref={ref}
      className="tb-cc"
      aria-label="Denetim Merkezi"
      onMouseEnter={() => { const r = ref.current!.getBoundingClientRect(); void ccHover("bar", true, r.left + r.width / 2); }}
      onMouseLeave={() => void ccHover("bar", false, 0)}
    >
      <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden>
        <rect x="3" y="4" width="18" height="7" rx="3.5" />
        <circle cx="16.5" cy="7.5" r="1.6" fill="currentColor" stroke="none" />
        <rect x="3" y="13" width="18" height="7" rx="3.5" />
        <circle cx="7.5" cy="16.5" r="1.6" fill="currentColor" stroke="none" />
      </svg>
    </span>
  );
}

/** Middle of the CPU / GPU / RAM group on the bar, CSS px. */
function statsCenter(): number {
  let l = Infinity;
  let r = -Infinity;
  document.querySelectorAll<HTMLElement>("[data-stat]").forEach((e) => {
    const b = e.getBoundingClientRect();
    l = Math.min(l, b.left);
    r = Math.max(r, b.right);
  });
  return (l + r) / 2;
}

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

function Chip({ name, c }: { name: string; c: { load?: number | null; temp?: number | null } }) {
  return (
    <span className="tb-stat" title={`${name} ${c.load != null ? Math.round(c.load) + "%" : ""}`}>
      <em>{name}</em>
      {c.temp != null && <b style={{ color: hot(c.temp) }}>{Math.round(c.temp)}°</b>}
      <Mini pct={c.load ?? 0} color="#7aa2ff" />
    </span>
  );
}

function BatteryStat() {
  const [b, setB] = useState<Battery | null>(null);
  useEffect(() => {
    const load = () => void batteryGet().then(setB);
    load();
    const t = setInterval(load, 5000);
    return () => clearInterval(t);
  }, []);
  if (!b) return null;
  return (
    <span className="tb-stat" title={`Pil %${b.percent}${b.charging ? " (şarj oluyor)" : ""}`}>
      <em>{b.charging ? "⚡" : "PİL"}</em>
      <b>{b.percent}%</b>
    </span>
  );
}

/** One widget of the top bar. Ids come from the layout's `top` list (the backend only lets `TOP_WIDGETS` through). */
function Item({ id }: { id: WidgetId }) {
  const s = useSensors();
  const now = useNow();
  if (id === "netspeed")
    return (
      <span className="tb-net" title="İnternet hızı">
        <span>↓ {speed(s.down ?? 0)}</span>
        <span>↑ {speed(s.up ?? 0)}</span>
      </span>
    );
  if (id === "cpuring") return <Chip name="CPU" c={s.cpu} />;
  if (id === "gpuring") return <Chip name="GPU" c={s.gpu} />;
  if (id === "memory") {
    const ram = s.ram.total > 0 ? (s.ram.used / s.ram.total) * 100 : 0;
    return (
      <span className="tb-stat" title={`RAM ${(s.ram.used / 1024 ** 3).toFixed(1)} / ${(s.ram.total / 1024 ** 3).toFixed(0)} GB`}>
        <em>RAM</em>
        <Mini pct={ram} color="#34d399" />
      </span>
    );
  }
  if (id === "batteryring") return <BatteryStat />;
  if (id === "clock") {
    const { time, date } = formatClock(now);
    return (
      <span
        className="tb-clock"
        onMouseEnter={(e) => { const r = e.currentTarget.getBoundingClientRect(); void prayerHover("bar", true, r.left + r.width / 2); }}
        onMouseLeave={() => void prayerHover("bar", false, 0)}
      >
        {date} {time}
      </span>
    );
  }
  // Every other widget: the dock's own tile, scaled down to fit the bar.
  return <div className="tb-scaled">{WIDGET_INFO[id].render()}</div>;
}

/** The top bar window. Left: icon and name of the app in front (the last one stays while none is, e.g. on the desktop). */
export function TopBar() {
  const apps = useEvent<AppEntry[]>(EVENTS.apps, []);
  const settings = useSettings();
  useEffect(() => {
    // A right click closes the card that is open under the pointer (capture: some buttons stop the event themselves).
    const close = () => void hoverClose();
    window.addEventListener("contextmenu", close, true);
    return () => window.removeEventListener("contextmenu", close, true);
  }, []);
  useEffect(() => {
    // No hover tooltips anywhere on the bar. The dock's own widgets are reused here and carry `title`s, so they are
    // stripped from the page as they appear instead of in every widget.
    const strip = () => document.querySelectorAll(".topbar [title]").forEach((e) => e.removeAttribute("title"));
    const mo = new MutationObserver(strip);
    mo.observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ["title"] });
    strip();
    return () => mo.disconnect();
  }, []);
  const last = useRef<AppEntry | null>(null);
  const front = apps.find((a) => a.focused);
  if (front) last.current = front;
  useEffect(() => {
    const t = setTimeout(() => void requestState(), 300); // the app list was sent before this page was listening
    return () => clearTimeout(t);
  }, []);
  useEffect(() => {
    if (!settings) return;
    document.documentElement.dataset.theme = settings.theme.preset;
    applyLook(settings);
  }, [settings]);
  const a = last.current;
  return (
    <div className="topbar" onMouseEnter={() => void setAnchor(true)} onPointerDown={() => void setAnchor(true)}>
      {a && (
        <div className="tb-app" key={a.id}>
          {a.iconDataUrl && <img src={a.iconDataUrl} width={16} height={16} alt="" draggable={false} />}
          <b>{a.name}</b>
        </div>
      )}
      {settings?.topbarMedia !== false && <MediaCenter />}
      <div className="tb-right">
        {(settings?.layout.top ?? []).map((id) => (
          // The widget's "Boyut" slider (Settings > Widget'lar) sizes it here while it sits on the bar.
          <div
            key={id}
            className="tb-item"
            style={{ zoom: settings?.topScales[id] ?? 1 }}
            {...(STATS.includes(id)
              ? {
                  // CPU, GPU and RAM open the system card below the middle of the three.
                  "data-stat": "",
                  onMouseEnter: () => void panelHover("bar", true, statsCenter()),
                  onMouseLeave: () => void panelHover("bar", false, 0),
                }
              : {})}
          >
            {id === "clock" && <SearchButton />}
            {id === "clock" && <CcButton />}
            <Item id={id} />
          </div>
        ))}
      </div>
    </div>
  );
}
