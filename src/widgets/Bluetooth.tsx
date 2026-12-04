import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { btGet, btHover, ccHover, type BtState } from "../lib/ipc";
import { along } from "../lib/axis";
import { BtIcon, batColor } from "./BtIcons";

const EMPTY: BtState = { available: false, on: false, devices: [] };

/** Bluetooth state: refreshed now and then, and at once when the popup changes something. */
export function useBluetooth(): BtState {
  const [s, setS] = useState<BtState>(EMPTY);
  useEffect(() => {
    let live = true;
    const load = () => void btGet().then((n) => live && setS((o) => (JSON.stringify(o) === JSON.stringify(n) ? o : n)));
    load();
    const t = setInterval(load, 10000);
    const un = listen("bt://changed", () => load());
    // A device's choice changed in the popup: apply it before the saved state comes back.
    const pref = listen<{ id: string; show: boolean; icon: string }>("bt://pref", (e) => {
      const { id, show, icon } = e.payload;
      setS((o) => ({ ...o, devices: o.devices.map((d) => (d.id === id ? { ...d, show, icon } : d)) }));
    });
    return () => {
      live = false;
      clearInterval(t);
      void un.then((f) => f());
      void pref.then((f) => f());
    };
  }, []);
  return s;
}

/** Pointer handlers: the popup opens while the pointer rests on the widget and closes when it leaves both. */
function useHoverOpen(ref: React.RefObject<HTMLDivElement | null>) {
  const top = location.hash === "#topbar";
  return {
    onMouseEnter: () => void (top ? ccHover("bar", true, along(ref.current!.getBoundingClientRect())) : btHover("bar", true, along(ref.current!.getBoundingClientRect()), top)),
    onMouseLeave: () => void (top ? ccHover("bar", false, 0) : btHover("bar", false, 0, top)),
  };
}

/** The Bluetooth mark, macOS Tahoe style: a bare, slightly bold glyph. White while on, dimmed while off. */
function BtBadge({ on, size = 24 }: { on: boolean; size?: number }) {
  const g = Math.round(size * 0.74);
  return (
    <span className={on ? "bt-glyph on" : "bt-glyph"} style={{ width: size, height: size }}>
      <svg width={g} height={g} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.3" strokeLinecap="round" strokeLinejoin="round" aria-hidden>
        <path d="M6.5 7.5l11 9-5.5 4.8V2.7l5.5 4.8-11 9" />
      </svg>
    </span>
  );
}

/** Bluetooth switch state and the devices the user chose to show: their icon and battery. */
export function Bluetooth() {
  const s = useBluetooth();
  const ref = useRef<HTMLDivElement>(null);
  const hover = useHoverOpen(ref);
  const shown = s.devices.filter((d) => d.connected); // hidden ones stay mounted so they can slide out and back in
  return (
    <div
      ref={ref}
      className={s.on ? "tile btw" : "tile btw off"}
      title={!s.available ? "Bluetooth bulunamadı" : s.on ? "Bluetooth açık" : "Bluetooth kapalı"}
      {...hover}
    >
      <span className="bt-main"><BtBadge on={s.on} /></span>
      {shown.map((d) => (
          <span className={s.on && d.show ? "bt-dev" : "bt-dev gone"} key={d.id} title={`${d.name}${d.battery != null ? ` %${d.battery}` : ""}`}>
            <BtIcon kind={d.icon} size={15} />
            {d.battery != null && <b style={{ color: batColor(d.battery) }}>{d.battery}%</b>}
          </span>
        ))}
    </div>
  );
}

/** Column version for a dock on a side edge: the switch icon, then one icon with its battery per device. */
export function SideBluetooth() {
  const s = useBluetooth();
  const ref = useRef<HTMLDivElement>(null);
  const hover = useHoverOpen(ref);
  const shown = s.devices.filter((d) => d.connected);
  return (
    <div ref={ref} className={s.on ? "tile side btw" : "tile side btw off"} title={s.on ? "Bluetooth açık" : "Bluetooth kapalı"} {...hover}>
      <BtBadge on={s.on} size={22} />
      {shown.map((d) => (
          <span className={s.on && d.show ? "bt-dev" : "bt-dev gone"} key={d.id} title={d.name}>
            <BtIcon kind={d.icon} size={14} />
            {d.battery != null && <b style={{ color: batColor(d.battery) }}>{d.battery}</b>}
          </span>
        ))}
    </div>
  );
}
