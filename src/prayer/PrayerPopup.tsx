import { useEffect, useMemo, useRef, useState } from "react";
import { EVENTS, prayerFit, prayerHover, prayerTimes, useEvent, type Prayer } from "../lib/ipc";
import { useGlass } from "../lib/useGlass";

type Slot = { key: string; name: string; at: Date };

const toDate = (date: string, hhmm: string) => {
  const [y, m, d] = date.split("-").map(Number);
  const [h, mi] = hhmm.split(":").map(Number);
  return new Date(y, m - 1, d, h, mi, 0);
};

const hms = (ms: number) => {
  const s = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  return { h, m, s: s % 60, text: `${h}:${String(m).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}` };
};

/** One small glyph per prayer: night, sunrise, noon, afternoon, sunset. */
function Glyph({ k }: { k: string }) {
  const p = { width: 18, height: 18, viewBox: "0 0 24 24", fill: "none", stroke: "currentColor", strokeWidth: 2, strokeLinecap: "round", strokeLinejoin: "round" } as const;
  if (k === "imsak" || k === "yatsi") return <svg {...p}><path d="M20 14.5A8 8 0 019.5 4a8 8 0 1010.5 10.5z" /></svg>;
  if (k === "gunes") return <svg {...p}><path d="M3 18h18M7 18a5 5 0 0110 0M12 4v4M4.6 9.6l2.1 2.1M19.4 9.6l-2.1 2.1" /></svg>;
  if (k === "ogle") return <svg {...p}><circle cx="12" cy="12" r="4" /><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" /></svg>;
  if (k === "ikindi") return <svg {...p}><circle cx="12" cy="13" r="3.5" /><path d="M12 4v2.5M5.2 7.2L7 9M18.8 7.2L17 9M3 20h18" /></svg>;
  return <svg {...p}><path d="M3 19h18M7 19a5 5 0 0110 0M12 9v3M12 12l-2-2M12 12l2-2" /></svg>;
}

/** The card the top bar clock opens: the next prayer with a countdown, and the day's times. */
export function PrayerPopup() {
  const glass = useGlass();
  const open = useEvent<boolean>(EVENTS.prayerOpen, false);
  const [data, setData] = useState<Prayer | null>(null);
  const [err, setErr] = useState("");
  const [now, setNow] = useState(() => new Date());
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    let live = true;
    void prayerTimes().then((d) => live && (setData(d), setErr(""))).catch((e) => live && setErr(String(e)));
    setNow(new Date());
    const t = setInterval(() => setNow(new Date()), 1000);
    return () => {
      live = false;
      clearInterval(t);
    };
  }, [open]);
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const ro = new ResizeObserver(() => void prayerFit(el.offsetHeight + 24));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const model = useMemo(() => {
    if (!data) return null;
    const today = data.days[0];
    const slots: Slot[] = today.times.map((t) => ({ key: t.key, name: t.name, at: toDate(today.date, t.time) }));
    const tomorrow = data.days[1]?.times[0];
    const after: Slot | null = tomorrow ? { key: tomorrow.key, name: tomorrow.name, at: toDate(data.days[1].date, tomorrow.time) } : null;
    return { slots, after, today: today.date };
  }, [data]);

  let nextI = -1;
  let next: Slot | null = null;
  let prev: Slot | null = null;
  if (model) {
    nextI = model.slots.findIndex((s) => s.at > now);
    next = nextI >= 0 ? model.slots[nextI] : model.after;
    prev = nextI > 0 ? model.slots[nextI - 1] : nextI < 0 ? model.slots[model.slots.length - 1] : null;
  }
  const left = next ? hms(next.at.getTime() - now.getTime()) : null;
  // Progress from the last prayer to the next; before the first one of the day, from midnight.
  const from = prev ? prev.at.getTime() : model ? toDate(model.today, "00:00").getTime() : 0;
  const frac = next && left ? Math.min(1, Math.max(0, (now.getTime() - from) / Math.max(1, next.at.getTime() - from))) : 0;
  const R = 34;
  const C = 2 * Math.PI * R;
  const soon = !!left && left.h === 0 && left.m < 15;

  return (
    <div className={`mx prayer mcard${open ? " in" : ""}${glass}`} onMouseEnter={() => void prayerHover("card", true, 0)} onMouseLeave={() => void prayerHover("card", false, 0)}>
      <div ref={box} className="pr-box">
        {!model && <div className="pr-empty">{err ? "Vakitler alınamadı" : "Vakitler yükleniyor…"}</div>}
        {model && next && left && (
          <>
            <div className="pr-hero">
              <div className={`pr-ring${soon ? " soon" : ""}`}>
                <svg width="84" height="84" viewBox="0 0 84 84" aria-hidden>
                  <circle cx="42" cy="42" r={R} fill="none" stroke="currentColor" strokeOpacity="0.14" strokeWidth="6" />
                  <circle cx="42" cy="42" r={R} fill="none" stroke="url(#prg)" strokeWidth="6" strokeLinecap="round" strokeDasharray={`${C * frac} ${C}`} transform="rotate(-90 42 42)" style={{ transition: "stroke-dasharray 900ms linear" }} />
                  <defs>
                    <linearGradient id="prg" x1="0" y1="0" x2="1" y2="1">
                      <stop offset="0%" stopColor="#7aa2ff" />
                      <stop offset="100%" stopColor="#34d399" />
                    </linearGradient>
                  </defs>
                </svg>
                <div className="pr-ring-mid">
                  <b>{left.h > 0 ? `${left.h}:${String(left.m).padStart(2, "0")}` : `${left.m}:${String(left.s).padStart(2, "0")}`}</b>
                  <i>{left.h > 0 ? "sa : dk" : "dk : sn"}</i>
                </div>
              </div>
              <div className="pr-next" key={next.key}>
                <span className="pr-label">Sonraki vakit</span>
                <b className="pr-name">{next.name}</b>
                <span className="pr-at">{String(next.at.getHours()).padStart(2, "0")}:{String(next.at.getMinutes()).padStart(2, "0")} · {left.text} kaldı</span>
              </div>
            </div>
            <div className="pr-list">
              {model.slots.map((s, i) => {
                const state = next && s.key === next.key && s.at === next.at ? "next" : s.at <= now ? "past" : "later";
                return (
                  <div key={s.key} className={`pr-row ${state}`}>
                    <span className="pr-ic"><Glyph k={s.key} /></span>
                    <span className="pr-rn">{s.name}</span>
                    <b>{String(s.at.getHours()).padStart(2, "0")}:{String(s.at.getMinutes()).padStart(2, "0")}</b>
                    {state === "past" && <svg className="pr-ok" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="3" strokeLinecap="round" strokeLinejoin="round" aria-hidden><path d="M5 12.5l4.5 4.5L19 7.5" /></svg>}
                    {i < 0 && null}
                  </div>
                );
              })}
            </div>
            <div className="pr-foot">
              <span>{data?.city}</span>
              <span>Diyanet hesabı</span>
            </div>
          </>
        )}
      </div>
    </div>
  );
}
