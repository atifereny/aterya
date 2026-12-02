import { useEffect, useState } from "react";
import { EVENTS, glassBlur, useEvent, useSettings } from "./ipc";
import { applyLook } from "./look";

/** For a popup page: puts the theme, the glass density and the dock look on <html>, and returns the classes its
 * `.mx` root needs (`glass`, plus `solid` while Windows' transparency effects are off). */
export function useGlass(): string {
  const settings = useSettings();
  const blur = useEvent<boolean | null>(EVENTS.glass, null);
  const [blurNow, setBlurNow] = useState(true);
  useEffect(() => {
    void glassBlur().then(setBlurNow);
  }, []);
  useEffect(() => {
    if (!settings) return;
    document.documentElement.dataset.theme = settings.theme.preset;
    document.documentElement.style.setProperty("--pn-a", String(settings.panelOpacity));
    applyLook(settings);
  }, [settings]);
  return (blur ?? blurNow) ? " glass" : " glass solid";
}
