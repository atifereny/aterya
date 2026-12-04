import { expect, it } from "vitest";
import { EVENTS } from "./ipc";

it("event names match the backend contract", () => {
  expect(Object.values(EVENTS)).toEqual([
    "apps://changed",
    "tray://changed",
    "media://changed",
    "media://sessions",
    "mediacard://open",
    "prayer://open",
    "prayernote://show",
    "net://open",
    "cc://open",
    "search://open",
    "weather://changed",
    "claude://changed",
    "battery://changed",
    "bt://open",
    "cal://open",
    "panel://open",
    "system://changed",
    "dock://visibility",
    "tray://flyout",
    "mixer://open",
    "settings://changed",
    "lang://open",
    "dock://glass",
  ]);
});
