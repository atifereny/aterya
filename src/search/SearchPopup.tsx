import { useEffect, useRef, useState } from "react";
import { EVENTS, searchApps, searchClose, searchFit, searchIcon, searchOpen, searchQuery, searchReveal, searchStatus, useEvent, type SearchHit } from "../lib/ipc";
import { useGlass } from "../lib/useGlass";

const icons = new Map<string, string>();

/** An item's icon, looked up once. */
function Icon({ id, kind, size }: { id: string; kind: string; size: number }) {
  const [src, setSrc] = useState(icons.get(id) ?? "");
  useEffect(() => {
    if (icons.has(id)) return setSrc(icons.get(id)!);
    let live = true;
    void searchIcon(id).then((u) => {
      icons.set(id, u);
      if (live) setSrc(u);
    });
    return () => {
      live = false;
    };
  }, [id]);
  return src ? <img src={src} width={size} height={size} alt="" draggable={false} /> : <span className={`sr-ph ${kind}`} style={{ width: size, height: size }} />;
}

const KIND = { app: "Uygulama", folder: "Klasör", file: "Dosya" } as const;

/** Spotlight-style search: type to find apps, folders and files at once; with nothing typed, the apps as a grid. */
export function SearchPopup() {
  const glass = useGlass();
  const open = useEvent<boolean>(EVENTS.searchOpen, false);
  const [q, setQ] = useState("");
  const [hits, setHits] = useState<SearchHit[]>([]);
  const [apps, setApps] = useState<SearchHit[]>([]);
  const [sel, setSel] = useState(0);
  const [status, setStatus] = useState({ indexing: false, count: 0 });
  const input = useRef<HTMLInputElement>(null);
  const box = useRef<HTMLDivElement>(null);
  const token = useRef(0);
  const [searching, setSearching] = useState(false);

  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const ro = new ResizeObserver(() => void searchFit(el.offsetHeight));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  useEffect(() => {
    if (!open) return;
    setQ("");
    setHits([]);
    setSel(0);
    void searchApps().then(setApps);
    void searchStatus().then(setStatus);
    const t = setTimeout(() => input.current?.focus(), 60);
    return () => clearTimeout(t);
  }, [open]);
  // Each keystroke asks again; an answer counts only if no newer question was asked since (and the card still shows that text).
  useEffect(() => {
    if (!q.trim()) {
      token.current++;
      setHits([]);
      setSearching(false);
      return;
    }
    setSearching(true);
    const mine = ++token.current;
    const t = setTimeout(() => {
      void searchQuery(q).then((r) => {
        if (mine !== token.current) return;
        setHits(r);
        setSel(0);
        setSearching(false);
      });
    }, 25);
    return () => clearTimeout(t);
  }, [q]);

  useEffect(() => {
    if (!open) return;
    const esc = (e: KeyboardEvent) => e.key === "Escape" && void searchClose();
    window.addEventListener("keydown", esc);
    return () => window.removeEventListener("keydown", esc);
  }, [open]);

  const act = (h: SearchHit, reveal = false) => (reveal && h.kind !== "app" ? void searchReveal(h.target) : void searchOpen(h.kind, h.target));
  const onKey = (e: React.KeyboardEvent) => {
    if (e.key === "Escape") return void searchClose();
    if (!hits.length) return;
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      setSel((s) => (s + (e.key === "ArrowDown" ? 1 : hits.length - 1)) % hits.length);
    } else if (e.key === "Enter") {
      act(hits[sel], e.ctrlKey);
    }
  };
  useEffect(() => {
    document.querySelector(".sr-row.sel")?.scrollIntoView({ block: "nearest" });
  }, [sel, hits]);

  return (
    <div className={`mx search mcard${open ? " in" : ""}${glass}`}>
      <div ref={box} className="sr-box">
        <div className="sr-field">
          <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" aria-hidden>
            <circle cx="11" cy="11" r="7" />
            <path d="M20 20l-3.6-3.6" />
          </svg>
          <input ref={input} value={q} onChange={(e) => setQ(e.target.value)} onKeyDown={onKey} placeholder="Uygulama, dosya ve klasör ara" spellCheck={false} autoComplete="off" />
          {status.indexing && <span className="sr-idx">dizinleniyor…</span>}
        </div>
        {q.trim() ? (
          <div className="sr-list">
            {hits.length === 0 && <div className="sr-empty">{searching ? "Aranıyor…" : status.indexing ? "Dosyalar dizinleniyor, birazdan tekrar dene" : "Sonuç yok"}</div>}
            {hits.map((h, i) => (
              <div key={`${h.kind}|${h.target}`} className={`sr-row${i === sel ? " sel" : ""}`} onMouseMove={() => setSel(i)} onClick={(e) => act(h, e.ctrlKey)} onContextMenu={(e) => { e.preventDefault(); act(h, true); }}>
                <span className="sr-ic"><Icon id={h.iconId} kind={h.kind} size={28} /></span>
                <span className="sr-tx">
                  <b>{h.name}</b>
                  <em>{h.detail}</em>
                </span>
                <span className="sr-kind">{KIND[h.kind]}</span>
              </div>
            ))}
            {hits.length > 0 && <div className="sr-hint">Enter: aç · Ctrl+Enter ya da sağ tık: klasöründe göster · Esc: kapat</div>}
          </div>
        ) : (
          <div className="sr-apps">
            <div className="sr-h">Uygulamalar</div>
            <div className="sr-grid">
              {apps.map((a) => (
                <button key={a.target} className="sr-app" onClick={() => act(a)} title={a.name}>
                  <Icon id={a.iconId} kind="app" size={44} />
                  <span>{a.name}</span>
                </button>
              ))}
              {apps.length === 0 && <div className="sr-empty">Uygulamalar yükleniyor…</div>}
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
