import { along } from "../lib/axis";
import { useRef } from "react";
import { EVENTS, ccHover, mixerHover, netHover, openQuickSettings, outdevToggle, setVolume, toggleMute, useEvent, type SystemState } from "../lib/ipc";
import { stepVolume } from "../lib/clock";
import { NetworkIcon, SpeakerIcon } from "./icons";

const NET_LABEL = { ethernet: "Ethernet", wifi: "Wi-Fi", offline: "Çevrimdışı" } as const;

/** Volume and network buttons: bare glyphs; the mixer and the network card open while the pointer rests on them. */
export function SystemControls() {
  const s = useEvent<SystemState>(EVENTS.system, { volume: 0, muted: false, network: "offline" });
  const vol = useRef<HTMLSpanElement>(null);
  const net = useRef<HTMLSpanElement>(null);
  const langAtDown = useRef(false);
  const langOpen = useEvent<boolean>(EVENTS.langOpen, false);
  const top = location.hash === "#topbar";
  return (
    <div className="tile system">
      <span
        ref={vol}
        onPointerDown={() => { langAtDown.current = langOpen; }}
        className="big sys-btn"
        title={`Ses %${s.volume}`}
        onMouseEnter={() => void (top ? ccHover("bar", true, along(vol.current!.getBoundingClientRect())) : mixerHover("bar", true, along(vol.current!.getBoundingClientRect()), top))}
        onMouseLeave={() => void (top ? ccHover("bar", false, 0) : mixerHover("bar", false, 0, top))}
        onClick={() => void toggleMute()}
        onContextMenu={(e) => {
          e.preventDefault();
          e.stopPropagation();
          void outdevToggle(along(vol.current!.getBoundingClientRect()), langAtDown.current);
        }}
        onWheel={(e) => void setVolume(stepVolume(s.volume, e.deltaY))}
      >
        <SpeakerIcon level={s.muted || s.volume === 0 ? "mute" : s.volume < 50 ? "low" : "high"} />
        <span className="dim">{s.volume}</span>
      </span>
      <span
        ref={net}
        className={s.network === "offline" ? "big sys-btn net-off" : "big sys-btn"}
        title={NET_LABEL[s.network]}
        onMouseEnter={() => void (top ? ccHover("bar", true, along(net.current!.getBoundingClientRect())) : netHover("bar", true, along(net.current!.getBoundingClientRect()), top))}
        onMouseLeave={() => void (top ? ccHover("bar", false, 0) : netHover("bar", false, 0, top))}
        onClick={() => void openQuickSettings()}
      >
        <NetworkIcon kind={s.network} />
        {s.network === "offline" && <span className="net-label">Bağlantı yok</span>}
      </span>
    </div>
  );
}
