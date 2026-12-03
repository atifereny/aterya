import { useEffect, useRef, useState } from "react";
import { EVENTS, netFit, netHover, netInfo, netOpenSettings, sensorsGet, useEvent, type NetInfo, type Sensors } from "../lib/ipc";
import { useGlass } from "../lib/useGlass";
import { NetworkIcon } from "../widgets/icons";

const speed = (b: number) => (b >= 1e6 ? `${(b / 1e6).toFixed(1)} MB/s` : b >= 1e3 ? `${Math.round(b / 1e3)} KB/s` : `${Math.round(b)} B/s`);
const link = (m: number) => (m >= 1000 ? `${m / 1000} Gbps` : `${m} Mbps`);
const KIND = { ethernet: "Ethernet", wifi: "Wi-Fi", offline: "Çevrimdışı" } as const;

function Bars({ n }: { n: number }) {
  return (
    <span className="nt-bars" aria-label={`Sinyal ${n}/5`}>
      {[1, 2, 3, 4, 5].map((i) => (
        <i key={i} className={i <= n ? "on" : ""} style={{ height: 4 + i * 3 }} />
      ))}
    </span>
  );
}

/** The card the network button opens: connection, address, speed and live traffic. */
export function NetPopup() {
  const glass = useGlass();
  const open = useEvent<boolean>(EVENTS.netOpen, false);
  const [info, setInfo] = useState<NetInfo | null>(null);
  const [s, setS] = useState<Pick<Sensors, "down" | "up">>({ down: 0, up: 0 });
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    let live = true;
    const load = () => {
      void netInfo().then((n) => live && setInfo(n));
      void sensorsGet().then((x) => live && setS({ down: x.down ?? 0, up: x.up ?? 0 }));
    };
    load();
    const t = setInterval(load, 1500);
    return () => {
      live = false;
      clearInterval(t);
    };
  }, [open]);
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const ro = new ResizeObserver(() => void netFit(el.offsetHeight + 24));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  const kind = info?.kind ?? "offline";
  const online = kind !== "offline";
  return (
    <div className={`mx net mcard${open ? " in" : ""}${glass}`} onMouseEnter={() => void netHover("card", true, 0, false)} onMouseLeave={() => void netHover("card", false, 0, false)}>
      <div ref={box} className="nt-box">
        <div className="nt-hero">
          <span className={online ? "nt-ic on" : "nt-ic"}><NetworkIcon kind={kind} /></span>
          <div className="nt-title">
            <b>{online ? info?.name || KIND[kind] : "Bağlantı yok"}</b>
            <span>{online ? `${KIND[kind]} · Bağlı` : "İnternete bağlı değil"}</span>
          </div>
          {info?.signal != null && <Bars n={info.signal} />}
        </div>
        {online && (
          <div className="nt-grid">
            <div className="nt-cell">
              <span>İndirme</span>
              <b><i className="d" />{speed(s.down)}</b>
            </div>
            <div className="nt-cell">
              <span>Yükleme</span>
              <b><i className="u" />{speed(s.up)}</b>
            </div>
            <div className="nt-cell">
              <span>IP adresi</span>
              <b>{info?.ip ?? "—"}</b>
            </div>
            <div className="nt-cell">
              <span>Bağlantı hızı</span>
              <b>{info?.linkMbps ? link(info.linkMbps) : "—"}</b>
            </div>
          </div>
        )}
        <button className="mc-open nt-btn" onClick={() => void netOpenSettings()}>
          Ağ ayarları
        </button>
      </div>
    </div>
  );
}
