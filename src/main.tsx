import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { Preview } from "./preview/Preview";
import { Mixer } from "./mixer/Mixer";
import { BtPopup } from "./bt/BtPopup";
import { CalPopup } from "./cal/CalPopup";
import { Settings } from "./settings/Settings";
import { Float } from "./float/Float";
import { LangPopup } from "./lang/LangPopup";
import { Tip } from "./tip/Tip";
import { TopBar } from "./topbar/TopBar";
import { PanelPopup } from "./panel/PanelPopup";
import { MediaCard } from "./topbar/MediaCard";
import { PrayerPopup } from "./prayer/PrayerPopup";
import { PrayerNote } from "./prayer/PrayerNote";
import { NetPopup } from "./net/NetPopup";
import { ControlCenter } from "./cc/ControlCenter";
import { SearchPopup } from "./search/SearchPopup";
import { Note } from "./notes/Note";
import "./styles/glass.css";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>{location.hash === "#preview" ? <Preview /> : location.hash === "#mixer" ? <Mixer /> : location.hash === "#bt" ? <BtPopup /> : location.hash === "#cal" ? <CalPopup /> : location.hash === "#settings" ? <Settings /> : location.hash === "#lang" ? <LangPopup /> : location.hash === "#tip" ? <Tip /> : location.hash === "#topbar" ? <TopBar /> : location.hash === "#panel" ? <PanelPopup /> : location.hash === "#mediacard" ? <MediaCard /> : location.hash === "#prayer" ? <PrayerPopup /> : location.hash === "#prayernote" ? <PrayerNote /> : location.hash === "#net" ? <NetPopup /> : location.hash === "#cc" ? <ControlCenter /> : location.hash === "#search" ? <SearchPopup /> : location.hash.startsWith("#note=") ? <Note /> : location.hash.startsWith("#float=") ? <Float /> : <App />}</React.StrictMode>,
);
