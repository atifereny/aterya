import { useEffect, useRef, useState } from "react";
import { EVENTS, glassBlur, openNotifications, panelHover, openTaskManager, panelFit, sensorsGet, topGet, useEvent, useSettings, type Sensors, type Top } from "../lib/ipc";
import { applyLook } from "../lib/look";

const EMPTY: Sensors = { cpu: {}, gpu: {}, ram: { used: 0, total: 0 }, down: 0, up: 0, disks: [], hwinfo: false };
const gb = (b: number) => `${(b / 1024 ** 3).toFixed(1)} GB`;
const mb = (b: number) => (b >= 1024 ** 3 ? gb(b) : `${Math.round(b / 1024 ** 2)} MB`);
const speed = (b: number) => (b >= 1e6 ? `${(b / 1e6).toFixed(1)} MB/s` : b >= 1e3 ? `${Math.round(b / 1e3)} KB/s` : `${Math.round(b)} B/s`);

/** One gauge tile: a round glyph, the number and a thick bar. The bar turns amber / red only when the load is high. */
function Gauge({ icon, label, big, small, pct }: { icon: React.ReactNode; label: string; big: string; small?: string; pct: number }) {
  const hot = pct >= 90 ? " hot" : pct >= 75 ? " warm" : "";
  return (
    <div className="sy-tile">
      <span className="sy-dot">{icon}</span>
      <div className="sy-tt">
        <span className="sy-lab">{label}</span>
        <b className="sy-big">{big}</b>
        {small && <em>{small}</em>}
      </div>
      <div className={`sy-bar${hot}`}>
        <i style={{ width: `${Math.min(100, Math.max(0, pct))}%` }} />
      </div>
    </div>
  );
}

const ic = { fill: "none", stroke: "currentColor", strokeWidth: 2, strokeLinecap: "round", strokeLinejoin: "round" } as const;
const I = {
  cpu: <svg width="18" height="18" viewBox="0 0 24 24" {...ic}><rect x="6" y="6" width="12" height="12" rx="2.5" /><path d="M9 2v3M15 2v3M9 19v3M15 19v3M2 9h3M2 15h3M19 9h3M19 15h3" /></svg>,
  gpu: <svg width="18" height="18" viewBox="0 0 24 24" {...ic}><rect x="2.5" y="7" width="19" height="10" rx="2.5" /><circle cx="9" cy="12" r="2.4" /><path d="M15 10v4M18 10v4" /></svg>,
  ram: <svg width="18" height="18" viewBox="0 0 24 24" {...ic}><rect x="3" y="8" width="18" height="8" rx="1.8" /><path d="M7 8v8M12 8v8M17 8v8M6 19v-3M18 19v-3" /></svg>,
  down: <svg width="14" height="14" viewBox="0 0 24 24" {...ic}><path d="M12 4v14M6 13l6 6 6-6" /></svg>,
  up: <svg width="14" height="14" viewBox="0 0 24 24" {...ic}><path d="M12 20V6M6 11l6-6 6 6" /></svg>,
};

/** What the panel shows; sample values stand in for the real ones in the settings preview. */
export const SAMPLE: { s: Sensors; top: Top } = {
  s: { cpu: { load: 18, temp: 56 }, gpu: { load: 9, temp: 42 }, ram: { used: 17.3 * 1024 ** 3, total: 31.1 * 1024 ** 3 }, down: 1.1e6, up: 27e3, disks: [], hwinfo: true },
  top: {
    cpu: [{ name: "Tarayıcı", icon: "", value: 3.9 }, { name: "Oyun", icon: "", value: 2.2 }, { name: "Kod düzenleyici", icon: "", value: 0.9 }],
    ram: [{ name: "Tarayıcı", icon: "", value: 2.0e9 }, { name: "Müzik", icon: "", value: 6.7e8 }, { name: "Kod düzenleyici", icon: "", value: 5.7e8 }],
  },
};

/** The panel's content: date, load bars, busiest apps. `live` makes the rows and the button work. */
export function PanelView({ s, top, live, boxRef }: { s: Sensors; top: Top; live: boolean; boxRef?: React.Ref<HTMLDivElement> }) {
  const ram = s.ram.total > 0 ? (s.ram.used / s.ram.total) * 100 : 0;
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
        <b className="pn-title">Sistem</b>
        <span className="pn-date">{s.hwinfo ? "Anlık durum" : "Sıcaklık için HWiNFO gerekli"}</span>
      </div>
      <div className="sy-grid">
        <Gauge icon={I.cpu} label="İşlemci" big={pct(s.cpu.load)} small={s.cpu.temp != null ? `${Math.round(s.cpu.temp)}°C` : undefined} pct={s.cpu.load ?? 0} />
        <Gauge icon={I.gpu} label="Ekran kartı" big={pct(s.gpu.load)} small={s.gpu.temp != null ? `${Math.round(s.gpu.temp)}°C` : undefined} pct={s.gpu.load ?? 0} />
        <Gauge icon={I.ram} label="Bellek" big={`${(s.ram.used / 1024 ** 3).toFixed(1)} GB`} small={`/ ${gb(s.ram.total)}`} pct={ram} />
      </div>
      <div className="sy-net">
        <span>{I.down} {speed(s.down ?? 0)}</span>
        <span>{I.up} {speed(s.up ?? 0)}</span>
      </div>
      <div className="sy-cols">
        <div className="sy-col">
          <div className="pn-h">En çok işlemci</div>
          {top.cpu.slice(0, 3).map((r) => row(r, `${r.value.toFixed(1)}%`))}
        </div>
        <div className="sy-col">
          <div className="pn-h">En çok bellek</div>
          {top.ram.slice(0, 3).map((r) => row(r, mb(r.value)))}
        </div>
      </div>
      <button className="sy-btn" onClick={() => live && void openNotifications()}>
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
    const ro = new ResizeObserver(() => void panelFit(el.offsetHeight));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  return (
    <div className={`mx panel mcard${open ? " in" : ""}${solid ? " solid" : ""}`} onMouseEnter={() => void panelHover("card", true, 0)} onMouseLeave={() => void panelHover("card", false, 0)}>
      <PanelView s={s} top={top} live boxRef={box} />
    </div>
  );
}
