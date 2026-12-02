import { useEffect, useRef, useState } from "react";
import { setPanelOpacity } from "../lib/ipc";
import { PanelView, SAMPLE } from "../panel/PanelPopup";

/** The top bar clock's panel as it looks, with its transparency and a replay of the opening animation. */
export function PanelCard({ opacity }: { opacity: number }) {
  // The slider follows the pointer at once; what goes to the backend (disk + every window) at most every 60 ms.
  const [v, setV] = useState(Math.round(opacity * 100));
  const drag = useRef({ busy: 0, sent: 0, timer: 0, last: 0 });
  useEffect(() => {
    if (Date.now() - drag.current.busy > 400) setV(Math.round(opacity * 100));
  }, [opacity]);
  const slide = (n: number) => {
    const d = drag.current;
    setV(n);
    d.busy = Date.now();
    d.last = n;
    if (d.timer) return;
    d.timer = window.setTimeout(() => {
      d.timer = 0;
      void setPanelOpacity(d.last / 100);
    }, Math.max(0, 60 - (Date.now() - d.sent)));
    d.sent = Date.now();
  };
  const [shown, setShown] = useState(true);
  const replay = () => {
    setShown(false);
    window.setTimeout(() => setShown(true), 380);
  };
  return (
    <div className="card static panelcard">
      <div className="meta">
        <b>Saat paneli</b>
        <span>Üst bardaki saate tıklayınca açılan panel. Sola çektikçe cam incelir ve arkası görünür, 0'da tamamen saydam kalır. Açılış animasyonunu yeniden izleyebilirsin.</span>
        <div className="slider">
          <label htmlFor="pn-op">Cam yoğunluğu</label>
          <input id="pn-op" type="range" min={0} max={100} value={v} onChange={(e) => slide(Number(e.target.value))} />
          <span>{v}</span>
        </div>
        <button className="keybtn" onClick={replay}>
          Animasyonu oynat
        </button>
      </div>
      <div className="pn-stage" style={{ ["--pn-a" as string]: v / 100, ["--pn-b" as string]: Math.min(1, v / 50) }}>
        <div className={shown ? "mx panel in pn-preview" : "mx panel pn-preview"}>
          <PanelView s={SAMPLE.s} top={SAMPLE.top} now={new Date()} live={false} />
        </div>
      </div>
    </div>
  );
}
