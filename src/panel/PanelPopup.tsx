import { useEffect, useRef, useState } from "react";
import { EVENTS, glassBlur, openNotifications, panelHover, openTaskManager, panelFit, sensorsGet, topGet, useEvent, useSettings, type Sensors, type Top } from "../lib/ipc";
import { applyLook } from "../lib/look";

const EMPTY: Sensors = { cpu: {}, gpu: {}, ram: { used: 0, total: 0 }, down: 0, up: 0, disks: [], hwinfo: false };
const gb = (b: number) => `${(b / 1024 ** 3).toFixed(1)} GB`;
const mb = (b: number) => (b >= 1024 ** 3 ? gb(b) : `${Math.round(b / 1024 ** 2)} MB`);
const speed = (b: number) => (b >= 1e6 ? `${(b / 1e6).toFixed(1)} MB/s` : b >= 1e3 ? `${Math.round(b / 1e3)} KB/s` : `${Math.round(b)} B/s`);

function Bar({ label, pct, right, color }: { label: string; pct: number; right: string; color: string }) {
  return (
    <div className="pn-bar">
      <div className="pn-bar-h">
        <span>{label}</span>
        <b>{right}</b>
      </div>
      <div className="pn-track">
        <i style={{ width: `${Math.min(100, Math.max(0, pct))}%`, background: color }} />
      </div>
    </div>
  );
}

/** What the panel shows; sample values stand in for the real ones in the settings preview. */
export const SAMPLE: { s: Sensors; top: Top } = {
  s: { cpu: { load: 18, temp: 56 }, gpu: { load: 9, temp: 42 }, ram: { used: 17.3 * 1024 ** 3, total: 31.1 * 1024 ** 3 }, down: 1.1e6, up: 27e3, disks: [], hwinfo: true },
  top: {
    cpu: [{ name: "Tarayıcı", icon: "", value: 3.9 }, { name: "Oyun", icon: "", value: 2.2 }, { name: "Kod düzenleyici", icon: "", value: 0.9 }],
    ram: [{ name: "Tarayıcı", icon: "", value: 2.0e9 }, { name: "Müzik", icon: "", value: 6.7e8 }, { name: "Kod düzenleyici", icon: "", value: 5.7e8 }],
  },
};

/** The panel's content: date, load bars, busiest apps. `live` makes the rows and the button work. */
export function PanelView({ s, top, now, live, boxRef }: { s: Sensors; top: Top; now: Date; live: boolean; boxRef?: React.Ref<HTMLDivElement> }) {
  const ram = s.ram.total > 0 ? (s.ram.used / s.ram.total) * 100 : 0;
  const temp = (t?: number | null) => (t != null ? ` · ${Math.round(t)}°` : "");
  const pct = (l?: number | null) => (l != null ? `${Math.round(l)}%` : "—");
  const row = (r: { name: string; icon: string }, value: string) => (
    <button key={r.name} className="pn-row" onClick={() => live && void openTaskManager()}>
      {r.icon ? <img src={r.icon} width={16} height={16} alt="" /> : <i className="pn-dot" />}
      <span>{r.name}</span>
      <b>{value}</b>
    </button>
  );
  return (
    <div ref={boxRef} className="pn-box">
      <div className="pn-head">
        <b className="pn-time">{now.toLocaleTimeString("tr-TR", { hour: "2-digit", minute: "2-digit" })}</b>
        <span className="pn-date">{now.toLocaleDateString("tr-TR", { weekday: "long", day: "numeric", month: "long" })}</span>
      </div>
      <Bar label="İşlemci" pct={s.cpu.load ?? 0} right={`${pct(s.cpu.load)}${temp(s.cpu.temp)}`} color="#7aa2ff" />
      <Bar label="Ekran kartı" pct={s.gpu.load ?? 0} right={`${pct(s.gpu.load)}${temp(s.gpu.temp)}`} color="#c084fc" />
      <Bar label="Bellek" pct={ram} right={`${gb(s.ram.used)} / ${gb(s.ram.total)}`} color="#34d399" />
      <div className="pn-net">
        <span>↓ {speed(s.down ?? 0)}</span>
        <span>↑ {speed(s.up ?? 0)}</span>
      </div>
      <div className="mx-sep" />
      <div className="pn-h">En çok işlemci</div>
      {top.cpu.slice(0, 3).map((r) => row(r, `${r.value.toFixed(1)}%`))}
      <div className="pn-h">En çok bellek</div>
      {top.ram.slice(0, 3).map((r) => row(r, mb(r.value)))}
      <div className="mx-sep" />
      <button className="cal-btn pn-notif" onClick={() => live && void openNotifications()}>
        Windows bildirimleri
      </button>
    </div>
  );
}

/** The top bar clock's panel window. Reads the sensors only while it is open. */
export function PanelPopup() {
  const open = useEvent<boolean>(EVENTS.panelOpen, false);
  const [s, setS] = useState<Sensors>(EMPTY);
  const [top, setTop] = useState<Top>({ cpu: [], ram: [] });
  const [now, setNow] = useState(() => new Date());
  const box = useRef<HTMLDivElement>(null);
  const settings = useSettings();
  const blur = useEvent<boolean | null>(EVENTS.glass, null);
  const [blurNow, setBlurNow] = useState(true);
  useEffect(() => {
    void glassBlur().then(setBlurNow);
  }, []);
  const solid = !(blur ?? blurNow);
  useEffect(() => {
    if (!settings) return;
    document.documentElement.dataset.theme = settings.theme.preset;
    document.documentElement.style.setProperty("--pn-a", String(settings.panelOpacity));
    applyLook(settings);
  }, [settings]);
  useEffect(() => {
    if (!open) return;
    const load = () => {
      setNow(new Date());
      void sensorsGet().then(setS);
      void topGet().then(setTop);
    };
    load();
    const t = setInterval(load, 2000);
    return () => clearInterval(t);
  }, [open]);
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const ro = new ResizeObserver(() => void panelFit(el.offsetHeight + 30));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  return (
    <div className={`mx panel mcard${open ? " in" : ""}${solid ? " solid" : ""}`} onMouseEnter={() => void panelHover("card", true, 0)} onMouseLeave={() => void panelHover("card", false, 0)}>
      <PanelView s={s} top={top} now={now} live boxRef={box} />
    </div>
  );
}
