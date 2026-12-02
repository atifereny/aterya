import { useEffect, useRef, useState } from "react";
import { EVENTS, glassBlur, openNotifications, openTaskManager, panelFit, sensorsGet, topGet, useEvent, useSettings, type Sensors, type Top } from "../lib/ipc";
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

/** The top bar clock's panel. Reads the sensors only while it is open. */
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
    document.documentElement.style.setProperty("--fill", String(settings.theme.opacity));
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
  const ram = s.ram.total > 0 ? (s.ram.used / s.ram.total) * 100 : 0;
  const temp = (t?: number | null) => (t != null ? ` · ${Math.round(t)}°` : "");
  const pct = (l?: number | null) => (l != null ? `${Math.round(l)}%` : "—");
  return (
    <div className={`mx panel${open ? " in" : ""}${solid ? " solid" : ""}`}>
      <div ref={box} className="pn-box">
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
        {top.cpu.slice(0, 3).map((r) => (
          <button key={r.name} className="pn-row" onClick={() => void openTaskManager()}>
            {r.icon && <img src={r.icon} width={16} height={16} alt="" />}
            <span>{r.name}</span>
            <b>{r.value.toFixed(1)}%</b>
          </button>
        ))}
        <div className="pn-h">En çok bellek</div>
        {top.ram.slice(0, 3).map((r) => (
          <button key={r.name} className="pn-row" onClick={() => void openTaskManager()}>
            {r.icon && <img src={r.icon} width={16} height={16} alt="" />}
            <span>{r.name}</span>
            <b>{mb(r.value)}</b>
          </button>
        ))}
        <div className="mx-sep" />
        <button className="cal-btn pn-notif" onClick={() => void openNotifications()}>
          Windows bildirimleri
        </button>
      </div>
    </div>
  );
}
