import { useEffect, useRef } from "react";
import { EVENTS, requestState, useEvent, type AppEntry } from "../lib/ipc";

/** The top bar window. Left: icon and name of the app in front (the last one stays while none is, e.g. on the desktop). */
export function TopBar() {
  const apps = useEvent<AppEntry[]>(EVENTS.apps, []);
  const last = useRef<AppEntry | null>(null);
  const front = apps.find((a) => a.focused);
  if (front) last.current = front;
  useEffect(() => {
    const t = setTimeout(() => void requestState(), 300); // the app list was sent before this page was listening
    return () => clearTimeout(t);
  }, []);
  const a = last.current;
  return (
    <div className="topbar">
      {a && (
        <div className="tb-app" key={a.id}>
          {a.iconDataUrl && <img src={a.iconDataUrl} width={16} height={16} alt="" draggable={false} />}
          <b>{a.name}</b>
        </div>
      )}
    </div>
  );
}
