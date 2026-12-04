import { useEffect, useRef, useState, type ReactNode } from "react";
import {
  EVENTS, brightnessGet, brightnessSet, btGet, btSetPower, ccFit, ccHover, desktopGoto, desktopsGet, mixerList, mixerSetMute, mixerSetVolume, netInfo, openSettingsPage, outdevList, outdevSet, requestState, setVolume, taskView,
  toggleMute, useEvent, wifiGet, wifiSet, type BtState, type Desktops, type Display, type Layout, type MixerApp, type NetInfo, type SystemState, type Wifi,
} from "../lib/ipc";
import { useGlass } from "../lib/useGlass";
import { BtIcon } from "../widgets/BtIcons";
import { NetworkIcon, SpeakerIcon } from "../widgets/icons";

/** "Hoparlör (PRO X 2 LIGHTSPEED)" -> "PRO X 2 LIGHTSPEED"; "VG27AQML1A (NVIDIA High Definition Audio)" -> "VG27AQML1A". */
function deviceName(full: string): string {
  const m = full.match(/^(.*?)\s*\((.*)\)\s*$/);
  if (!m) return full;
  const generic = /^(hoparlör(ler)?|kulaklık(lar)?|kulaklık|mikrofon|dijital çıkış|speakers?|headphones?|headset|digital output)$/i;
  return generic.test(m[1].trim()) || !m[1].trim() ? m[2] : m[1].trim();
}

const ico = { fill: "none", stroke: "currentColor", strokeWidth: 2, strokeLinecap: "round", strokeLinejoin: "round" } as const;

/** One tile: a round glyph, a title and a line under it; lit when `on`. */
function Tile({ on, icon, title, sub, onClick, onContext, onChevron, children, className = "" }: { on: boolean; icon: ReactNode; title: string; sub: string; onClick: () => void; onContext?: () => void; onChevron?: () => void; children?: ReactNode; className?: string }) {
  return (
    <div className={`cc-tile ${className}${on ? " on" : ""}`} onClick={onClick} onContextMenu={(e) => { e.preventDefault(); onContext?.(); }} role="button" tabIndex={0}>
      <span className="cc-dot">{icon}</span>
      <span className="cc-tt">
        <b>{title}</b>
        <em>{sub}</em>
      </span>
      {onChevron && (
        <button className="cc-chev" aria-label="Ayrıntılar" onClick={(e) => { e.stopPropagation(); onChevron(); }}>
          <svg width="14" height="14" viewBox="0 0 24 24" {...ico}><path d="M9 6l6 6-6 6" /></svg>
        </button>
      )}
      {children}
    </div>
  );
}

/** A thick rounded slider with a glyph at its left end, like the macOS control center's. */
function Slider({ value, onChange, icon, label }: { value: number; onChange: (v: number) => void; icon: ReactNode; label: string }) {
  return (
    <div className="cc-slide" style={{ ["--p" as string]: `${value}%` }}>
      <span className="cc-slide-ic">{icon}</span>
      <input type="range" min={0} max={100} value={value} onChange={(e) => onChange(Number(e.target.value))} aria-label={label} />
    </div>
  );
}

const sun = <svg width="15" height="15" viewBox="0 0 24 24" {...ico}><circle cx="12" cy="12" r="4" /><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" /></svg>;
const chevDown = (open: boolean) => (
  <svg width="14" height="14" viewBox="0 0 24 24" {...ico} style={{ transform: open ? "rotate(180deg)" : "none", transition: "transform 240ms cubic-bezier(0.22,1,0.36,1)" }}><path d="M6 9l6 6 6-6" /></svg>
);

/** The control center card: network, Bluetooth, desktops, display and sound in one place. */
export function ControlCenter() {
  const glass = useGlass();
  const open = useEvent<boolean>(EVENTS.ccOpen, false);
  const sys = useEvent<SystemState>(EVENTS.system, { volume: 0, muted: false, network: "offline" });
  const [bt, setBt] = useState<BtState>({ available: false, on: false, devices: [] });
  const [wifi, setWifi] = useState<Wifi>({ available: false, on: false });
  const [net, setNet] = useState<NetInfo | null>(null);
  const [desk, setDesk] = useState<Desktops>({ count: 1, current: 0 });
  const [bright, setBright] = useState<Display[]>([]);
  const [outs, setOuts] = useState<Layout[]>([]);
  const [more, setMore] = useState<"bt" | "out" | null>(null);
  const box = useRef<HTMLDivElement>(null);
  const volAt = useRef(0);
  const [vol, setVol] = useState<number | null>(null);
  const brAt = useRef(0);
  const [apps, setApps] = useState<MixerApp[]>([]);
  const appAt = useRef(0);

  useEffect(() => {
    const t = setTimeout(() => void requestState(), 300);
    return () => clearTimeout(t);
  }, []);
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const ro = new ResizeObserver(() => void ccFit(el.offsetHeight));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  useEffect(() => {
    if (!open) {
      setMore(null);
      return;
    }
    let live = true;
    const load = () => {
      void btGet().then((s) => live && setBt(s));
      void wifiGet().then((s) => live && setWifi(s));
      void netInfo().then((s) => live && setNet(s));
      void desktopsGet().then((s) => live && setDesk(s));
      void outdevList().then((s) => live && setOuts(s));
      void mixerList().then((s) => live && Date.now() - appAt.current > 800 && setApps(s));
    };
    load();
    const t = setInterval(load, 2000);
    return () => {
      live = false;
      clearInterval(t);
    };
  }, [open]);

  // Brightness is slow to read (every display answers over DDC/CI): once per opening, never while a slider is in use.
  useEffect(() => {
    if (!open) return;
    let live = true;
    void brightnessGet().then((s) => live && Date.now() - brAt.current > 800 && setBright(s));
    return () => {
      live = false;
    };
  }, [open]);

  const shownVol = vol ?? (sys.muted ? 0 : sys.volume);
  useEffect(() => {
    if (vol != null && Date.now() - volAt.current > 700) setVol(null);
  }, [sys.volume, sys.muted, vol]);
  const slideVol = (v: number) => {
    volAt.current = Date.now();
    setVol(v);
    void setVolume(v);
  };
  // One change in flight per display; while it runs only the newest value is kept, then sent.
  const brBusy = useRef<Record<number, boolean>>({});
  const brNext = useRef<Record<number, number>>({});
  const sendBr = (index: number, percent: number) => {
    if (brBusy.current[index]) {
      brNext.current[index] = percent;
      return;
    }
    brBusy.current[index] = true;
    void brightnessSet(index, percent).finally(() => {
      brBusy.current[index] = false;
      const next = brNext.current[index];
      if (next != null) {
        delete brNext.current[index];
        sendBr(index, next);
      }
    });
  };
  const slideBr = (index: number, percent: number) => {
    brAt.current = Date.now();
    setBright((b) => b.map((d) => (d.index === index ? { ...d, percent } : d)));
    sendBr(index, percent);
  };

  const patchApp = (id: string, p: Partial<MixerApp>) => {
    appAt.current = Date.now();
    setApps((a) => a.map((x) => (x.id === id ? { ...x, ...p } : x)));
  };

  const wired = sys.network === "ethernet";
  const netOn = sys.network !== "offline" && (wired || wifi.on);
  const netSub = sys.network === "offline" ? (wifi.available && !wifi.on ? "Kapalı" : "Bağlı değil") : net?.name || (wired ? "Ethernet" : "Wi-Fi");
  const out = outs.find((o) => o.current);
  const connected = bt.devices.filter((d) => d.connected);
  const btSub = !bt.available ? "Bulunamadı" : !bt.on ? "Kapalı" : connected.length ? connected.map((d) => d.name).join(", ") : "Açık";

  return (
    <div className={`mx cc mcard${open ? " in" : ""}${glass}`} onMouseEnter={() => void ccHover("card", true, 0)} onMouseLeave={() => void ccHover("card", false, 0)}>
      <div ref={box} className="cc-box">
        <div className="cc-grid">
          <Tile
            className="cc-net"
            on={netOn}
            icon={<NetworkIcon kind={sys.network === "offline" && wifi.available ? "wifi" : sys.network} />}
            title={wired ? "Ethernet" : "Wi-Fi"}
            sub={netSub}
            onClick={() => (wifi.available && !wired ? void wifiSet(!wifi.on).then(() => wifiGet().then(setWifi)) : openSettingsPage("wifi"))}
            onContext={() => openSettingsPage("wifi")}
          />
          <Tile
            className="cc-bt"
            on={bt.on}
            icon={<BtIcon kind="bluetooth" size={18} />}
            title="Bluetooth"
            sub={btSub}
            onClick={() => bt.available && void btSetPower(!bt.on).then(() => btGet().then(setBt))}
            onContext={() => setMore(more === "bt" ? null : "bt")}
            onChevron={bt.available ? () => setMore(more === "bt" ? null : "bt") : undefined}
          />
          <div className="cc-desk">
            <b>Masaüstleri</b>
            <div className="cc-dots">
              {Array.from({ length: Math.max(1, desk.count) }, (_, i) => (
                <button key={i} className={i === desk.current ? "on" : ""} aria-label={`Masaüstü ${i + 1}`} onClick={() => { void desktopGoto(desk.current, i); setDesk({ ...desk, current: i }); }}>
                  {i + 1}
                </button>
              ))}
            </div>
            <div className="cc-desk-ctl">
              <button aria-label="Önceki masaüstü" disabled={desk.current === 0} onClick={() => { void desktopGoto(desk.current, desk.current - 1); setDesk({ ...desk, current: desk.current - 1 }); }}>
                <svg width="16" height="16" viewBox="0 0 24 24" {...ico}><path d="M15 6l-6 6 6 6" /></svg>
              </button>
              <button aria-label="Görev görünümü" title="Görev görünümü: masaüstü ekle, pencere taşı" onClick={() => void taskView()}>
                <svg width="16" height="16" viewBox="0 0 24 24" {...ico}><rect x="3" y="5" width="13" height="10" rx="2" /><path d="M8 19h13V9" /></svg>
              </button>
              <button aria-label="Sonraki masaüstü" disabled={desk.current >= desk.count - 1} onClick={() => { void desktopGoto(desk.current, desk.current + 1); setDesk({ ...desk, current: desk.current + 1 }); }}>
                <svg width="16" height="16" viewBox="0 0 24 24" {...ico}><path d="M9 6l6 6-6 6" /></svg>
              </button>
            </div>
          </div>
        </div>

        {more === "bt" && (
          <div className="cc-list">
            {bt.devices.length === 0 && <div className="cc-empty">{bt.on ? "Eşleşmiş cihaz yok" : "Bluetooth kapalı: cihazlar için önce aç"}</div>}
            {bt.devices.map((d) => (
              <button key={d.id} className={`cc-item${d.connected ? " on" : ""}`} onClick={() => openSettingsPage("bluetooth")} title="Bağlanmak ya da koparmak için Windows Bluetooth ayarları açılır">
                <span className="cc-item-ic"><BtIcon kind={d.icon} size={16} /></span>
                <span className="cc-item-n">{d.name}</span>
                <em>{d.connected ? (d.battery != null ? `%${d.battery}` : "Bağlı") : "Bağlı değil"}</em>
              </button>
            ))}
          </div>
        )}

        <div className="cc-sec">
          <b>Ekran</b>
          {bright.length === 0 && <div className="cc-empty">Parlaklığı ayarlanabilen ekran yok</div>}
          {bright.map((d, i) => (
            <div key={d.index} className="cc-disp">
              <span className="cc-disp-n">
                {d.name || `Ekran ${i + 1}`}
                <i>{d.percent}%</i>
              </span>
              <Slider value={d.percent} onChange={(v) => slideBr(d.index, v)} icon={sun} label={`${d.name || `Ekran ${i + 1}`} parlaklığı`} />
            </div>
          ))}
        </div>

        <div className="cc-sec">
          <div className="cc-sec-h">
            <b>Ses</b>
            <button className="cc-link" onClick={() => setMore(more === "out" ? null : "out")}>
              {out ? deviceName(out.name) : "Çıkış"}
              {chevDown(more === "out")}
            </button>
          </div>
          <Slider
            value={shownVol}
            onChange={slideVol}
            icon={<button className="cc-mute" aria-label={sys.muted ? "Sesi aç" : "Sustur"} onClick={(e) => { e.preventDefault(); void toggleMute(); }}><SpeakerIcon level={sys.muted || sys.volume === 0 ? "mute" : sys.volume < 50 ? "low" : "high"} size={16} /></button>}
            label="Ses"
          />
          {apps.length > 0 && (
            <div className="cc-apps">
              {apps.map((a) => (
                <div key={a.id} className={`cc-disp${a.muted ? " muted" : ""}`}>
                  <span className="cc-disp-n">
                    <span>{a.name}</span>
                    <i>{a.muted ? "Sessiz" : `${a.volume}%`}</i>
                  </span>
                  <Slider
                    value={a.muted ? 0 : a.volume}
                    onChange={(v) => {
                      patchApp(a.id, { volume: v, muted: false });
                      if (a.muted) void mixerSetMute(a.id, false);
                      void mixerSetVolume(a.id, v);
                    }}
                    icon={
                      <button className="cc-mute" aria-label={a.muted ? `${a.name} sesini aç` : `${a.name} uygulamasını sustur`} onClick={(e) => { e.preventDefault(); patchApp(a.id, { muted: !a.muted }); void mixerSetMute(a.id, !a.muted); }}>
                        {a.icon ? <img src={a.icon} width={18} height={18} alt="" draggable={false} /> : <SpeakerIcon level={a.muted ? "mute" : "high"} size={16} />}
                      </button>
                    }
                    label={`${a.name} sesi`}
                  />
                </div>
              ))}
            </div>
          )}
          {more === "out" && (
            <div className="cc-list in-sec">
              {outs.map((o) => (
                <button key={o.hkl} className={`cc-item${o.current ? " on" : ""}`} onClick={() => void outdevSet(o.hkl).then(() => outdevList().then(setOuts))}>
                  <span className="cc-item-ic"><SpeakerIcon level="high" size={15} /></span>
                  <span className="cc-item-n">{o.name}</span>
                  {o.current && <svg width="14" height="14" viewBox="0 0 24 24" {...ico} strokeWidth={3}><path d="M5 12.5l4.5 4.5L19 7.5" /></svg>}
                </button>
              ))}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
