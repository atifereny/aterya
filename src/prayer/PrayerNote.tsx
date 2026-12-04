import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { EVENTS, prayerNoteClose, prayerNoteFit, useEvent } from "../lib/ipc";
import { useGlass } from "../lib/useGlass";
import { Glyph } from "./PrayerPopup";

interface Note {
  key: string;
  name: string;
  time: string;
  minutesLeft: number;
}

/** The notice that slides out of the bar when a prayer time comes (or a few minutes before). */
export function PrayerNote() {
  const glass = useGlass();
  const open = useEvent<boolean>(EVENTS.prayerNoteOpen, false);
  const [n, setN] = useState<Note | null>(null);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const un = listen<Note>("prayernote://data", (e) => setN(e.payload));
    return () => void un.then((f) => f());
  }, []);
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const ro = new ResizeObserver(() => void prayerNoteFit(Math.max(el.offsetHeight, 1)));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  const at = n?.minutesLeft === 0;
  return (
    <div className={`mx pnote mcard${open ? " in" : ""}${glass}`} onClick={() => void prayerNoteClose()}>
      <div ref={box} className="pnt-box">
        {n && (
          <>
            <span className={`pnt-dot${at ? " now" : ""}`}><Glyph k={n.key} size={24} /></span>
            <div className="pnt-tx">
              <b>{at ? `${n.name} vakti girdi` : `${n.name} vaktine ${n.minutesLeft} dakika`}</b>
              <em>{at ? n.time : `Saat ${n.time}`}</em>
            </div>
          </>
        )}
      </div>
    </div>
  );
}
