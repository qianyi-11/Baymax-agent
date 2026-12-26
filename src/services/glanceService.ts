import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { AppTime } from "./usageService";

/**
 * The numbers in the hover bubble. The page can only ask for them, and only
 * gets them while the bubble is on screen.
 */
export interface Glance {
  screenTimeOn: boolean;
  screenSecondsToday: number;
  topApp: AppTime | null;
  /** `null` if Claude Code's logs are not on this PC. */
  claudeTokensToday: number | null;
  /** False while Claude Code's logs are still being read. */
  claudeComplete: boolean;
  baymaxTokensToday: number;
}

export interface GlanceApi {
  /** `null` while the bubble is hidden (the shell then reads nothing). */
  load: () => Promise<Glance | null>;
  /** Calls `handler` each time the bubble is shown. Returns a cleanup function. */
  onShown: (handler: () => void) => () => void;
}

const desktopApi: GlanceApi = {
  load: () => invoke<Glance | null>("glance_data"),
  onShown: (handler) => {
    let stop: (() => void) | undefined;
    let cancelled = false;
    listen("glance://shown", handler)
      .then((unlisten) => {
        if (cancelled) unlisten();
        else stop = unlisten;
      })
      .catch((error) => console.error("[glance] could not listen", error));
    return () => {
      cancelled = true;
      stop?.();
    };
  },
};

/** Development only: made-up numbers when the page is opened in a browser. */
export async function loadGlanceApi(): Promise<GlanceApi> {
  if (import.meta.env.DEV && !isTauri()) {
    const { createPreviewGlance } = await import("../glance/previewGlance");
    return createPreviewGlance();
  }
  return desktopApi;
}
