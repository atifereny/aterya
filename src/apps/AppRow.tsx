import { useEffect, useRef, useState } from "react";
import { appClick, appsReorder, appMenuToggle, tipHide, tipShow, AppEntry, EVENTS, previewHover, previewLeave, startMenu, useEvent, useSettings } from "../lib/ipc";
import { StartIcon } from "../lib/StartIcon";
import { ICON_GAP, iconSizeFor } from "../lib/fit";
import { along, isVertical } from "../lib/axis";

const MAX_DOTS = 4; // one dot per open window, capped so the row stays tidy

type Row = { app: AppEntry; state: "" | "in" | "leaving" };
const LEAVE_MS = 300;

/** The apps with enter and leave states, so an app joining the dock grows in and one leaving shrinks away instead of popping. */
function useAnimatedApps(apps: AppEntry[]): Row[] {
  const [rows, setRows] = useState<Row[]>(() => apps.map((app) => ({ app, state: "" })));
  const ready = useRef(false); // the first list (dock start) appears without animation
  const prev = useRef<AppEntry[]>(apps);
  useEffect(() => {
    const t = setTimeout(() => (ready.current = true), 1500);
    return () => clearTimeout(t);
  }, []);
  useEffect(() => {
    const old = prev.current;
    prev.current = apps;
    const ids = new Set(apps.map((a) => a.id));
    const oldIds = new Set(old.map((a) => a.id));
    setRows((cur) => {
      const out: Row[] = apps.map((app) => {
        const was = cur.find((r) => r.app.id === app.id);
        return { app, state: was && was.state !== "leaving" ? was.state : ready.current && !oldIds.has(app.id) ? "in" : "" };
      });
      if (ready.current) {
        cur.forEach((r, i) => {
          if (!ids.has(r.app.id)) out.splice(Math.min(i, out.length), 0, { app: r.app, state: "leaving" });
        });
      }
      return out;
    });
    const t = setTimeout(() => setRows((cur) => cur.filter((r) => r.state !== "leaving" || ids.has(r.app.id))), LEAVE_MS + 40);
    return () => clearTimeout(t);
  }, [apps]);
  return rows;
}

export function AppRow({ availablePx }: { availablePx: number }) {
  const cfg = useSettings();
  const indicator = cfg?.indicator || "dot";
  const startIcon = cfg?.startIcon || "windows";
  const apps = useEvent<AppEntry[]>(EVENTS.apps, []);
  const rows = useAnimatedApps(apps);
  const menuOpen = useEvent<boolean>(EVENTS.langOpen, false);
  const menuAtDown = useRef(false);
  const tipTimer = useRef(0);
  const showTip = (text: string, sub: string, icon: string, el: HTMLElement) => {
    window.clearTimeout(tipTimer.current);
    const r = el.getBoundingClientRect();
    tipTimer.current = window.setTimeout(() => void tipShow(text, sub, icon, along(r)), 380);
  };
  const hideTip = () => {
    window.clearTimeout(tipTimer.current);
    void tipHide();
  };
  // Press and drag an app to move it: the row reorders under the pointer and the new order is saved on release.
  const [order, setOrder] = useState<string[] | null>(null);
  const [dragId, setDragId] = useState<string | null>(null);
  const press = useRef<{ id: string; x: number; y: number } | null>(null);
  const dragged = useRef(false); // the release that ends a drag must not count as a click
  useEffect(() => {
    if (!press.current) setOrder(null); // the backend's list has arrived
  }, [apps]);
  const rank = (id: string) => {
    const i = order?.indexOf(id) ?? -1;
    return i < 0 ? Number.MAX_SAFE_INTEGER : i;
  };
  const shown = order ? [...rows].sort((a, b) => rank(a.app.id) - rank(b.app.id)) : rows;
  const dragEnd = () => {
    if (press.current && dragged.current && order) void appsReorder(order);
    press.current = null;
    setDragId(null);
  };
  const dragMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const p = press.current;
    if (!p) return;
    if (!(e.buttons & 1)) return dragEnd();
    if (!dragged.current) {
      if (Math.hypot(e.clientX - p.x, e.clientY - p.y) < 6) return;
      dragged.current = true;
      e.currentTarget.setPointerCapture(e.pointerId);
      setDragId(p.id);
      hideTip();
      void previewLeave();
    }
    const pos = isVertical() ? e.clientY : e.clientX;
    const others = [...e.currentTarget.querySelectorAll<HTMLElement>("[data-app]")].filter((el) => el.dataset.app !== p.id);
    const at = others.filter((el) => along(el.getBoundingClientRect()) < pos).length;
    const next = others.map((el) => el.dataset.app!);
    next.splice(at, 0, p.id);
    setOrder((o) => (o && o.join("\n") === next.join("\n") ? o : next));
  };
  const gap = cfg?.iconGap ?? ICON_GAP;
  const size = iconSizeFor(apps.length + 1, availablePx, cfg?.iconSize, gap);
  const box = { width: size + 12, height: size + 12 };
  return (
    <div className={dragId ? "app-row dragging" : "app-row"} data-apps onPointerMove={dragMove} onPointerUp={dragEnd} onPointerCancel={dragEnd} style={{ display: "flex", flexDirection: cfg?.dockEdge === "left" || cfg?.dockEdge === "right" ? "column" : "row", alignItems: "center", gap }}>
      <div className="app" style={box} onMouseEnter={(e) => showTip("Başlat", "Windows", "", e.currentTarget)} onMouseLeave={hideTip} onClick={() => { hideTip(); void startMenu(); }}
        onPointerDown={() => { menuAtDown.current = menuOpen; }}
        onContextMenu={(e) => {
          e.preventDefault();
          e.stopPropagation();
          const r = e.currentTarget.getBoundingClientRect();
          void appMenuToggle(along(r), "winx", menuAtDown.current);
        }}>
        <StartIcon kind={startIcon} size={size * 0.8} />
      </div>
      {shown.map(({ app: a, state }) => (
        <div
          key={a.id}
          data-app={state === "leaving" ? undefined : a.id}
          className={`app${dragId === a.id ? " held" : ""}${a.attention ? " attn" : ""}${state === "in" ? " enter" : state === "leaving" ? " leaving" : ""}`}
          style={box}
          onMouseEnter={(e) => {
            if (press.current && dragged.current) return;
            if (a.windowCount > 0) {
              const r = e.currentTarget.getBoundingClientRect();
              void previewHover(a.id, along(r));
            } else {
              showTip(a.name, a.pinned ? "Çalışmıyor · açmak için tıkla" : "Açmak için tıkla", a.iconDataUrl, e.currentTarget);
            }
          }}
          onMouseLeave={() => {
            hideTip();
            void previewLeave();
          }}
          onPointerDown={(e) => {
            menuAtDown.current = menuOpen;
            dragged.current = false;
            if (e.button === 0) press.current = { id: a.id, x: e.clientX, y: e.clientY };
          }}
          onContextMenu={(e) => {
            e.preventDefault();
            e.stopPropagation(); // the dock bar behind opens the settings on right-click
            void previewLeave();
            const r = e.currentTarget.getBoundingClientRect();
            void appMenuToggle(along(r), a.id, menuAtDown.current);
          }}
          onClick={() => {
            if (dragged.current) return;
            hideTip();
            void previewLeave();
            void appClick(a.id);
          }}
        >
          <AppIcon app={a} size={size} />
          {a.badge > 0 && <b className="badge">{a.badge > 99 ? "99+" : a.badge}</b>}
          {a.windowCount > 0 && (
            <div className={`${a.focused ? "dots focused" : "dots"} ind-${indicator}`}>
              {Array.from({ length: Math.min(a.windowCount, MAX_DOTS) }, (_, i) => (
                <i key={i} />
              ))}
            </div>
          )}
        </div>
      ))}
    </div>
  );
}

// Empty or undecodable icon: a letter tile instead of the browser's alt text.
function AppIcon({ app, size }: { app: AppEntry; size: number }) {
  const [bad, setBad] = useState(false);
  if (!app.iconDataUrl || bad)
    return (
      <div style={{ width: size, height: size, borderRadius: 8, background: "rgba(255,255,255,0.22)", display: "grid", placeItems: "center", fontWeight: 700, fontSize: size * 0.5 }}>
        {[...app.name][0]?.toUpperCase() ?? "?"}
      </div>
    );
  return <img src={app.iconDataUrl} width={size} height={size} alt="" draggable={false} onError={() => setBad(true)} />;
}
