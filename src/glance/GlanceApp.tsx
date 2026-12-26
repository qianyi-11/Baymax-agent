import { useEffect, useState } from "react";
import { formatCount, formatDuration } from "../services/formatTime";
import type { Glance, GlanceApi } from "../services/glanceService";

/**
 * How often the numbers are asked for while the bubble is showing. Nothing
 * is asked while it is hidden: the shell says when it is shown again.
 */
const REFRESH_MS = 1_000;

interface GlanceAppProps {
  api: GlanceApi;
}

/**
 * The hover bubble: today's screen time and token counts at a glance.
 * Shown by the desktop shell after the cursor rests on Baymax for 3 seconds;
 * clicks pass through it, and it never takes the keyboard.
 */
export function GlanceApp({ api }: GlanceAppProps) {
  const [glance, setGlance] = useState<Glance | null>(null);

  useEffect(() => {
    let stopped = false;
    let timer: number | undefined;
    /** True while a request is on its way; only one loop ever runs. */
    let busy = false;
    /** Shown again while a request was on its way: ask once more after it. */
    let again = false;

    const refresh = async () => {
      window.clearTimeout(timer);
      if (busy) {
        again = true;
        return;
      }
      busy = true;
      again = false;
      let showing = true;
      try {
        const next = await api.load();
        if (stopped) return;
        // `null`: hidden. Keep the last numbers for next time and stop
        // asking until the bubble is shown again.
        if (next) setGlance(next);
        else showing = false;
      } catch (error) {
        console.error("[glance]", error);
      }
      busy = false;
      if (stopped) return;
      if (again) void refresh();
      else if (showing) timer = window.setTimeout(refresh, REFRESH_MS);
    };

    const stopListening = api.onShown(() => void refresh());
    void refresh();
    return () => {
      stopped = true;
      window.clearTimeout(timer);
      stopListening();
    };
  }, [api]);

  if (!glance) {
    return (
      <main className="glance">
        <p className="glance__quiet">Counting…</p>
      </main>
    );
  }

  return (
    <main className="glance">
      {glance.screenTimeOn ? (
        <>
          <div className="glance__row">
            <span>Screen on today</span>
            <strong>{formatDuration(glance.screenSecondsToday)}</strong>
          </div>
          {glance.topApp && (
            <div className="glance__row">
              <span className="glance__app" title={glance.topApp.name}>
                Most used: {glance.topApp.name}
              </span>
              <strong>{formatDuration(glance.topApp.seconds)}</strong>
            </div>
          )}
        </>
      ) : (
        <p className="glance__quiet">Screen time is off. Turn it on in Screen time &amp; AI usage.</p>
      )}
      {glance.claudeTokensToday !== null && (
        <div className="glance__row">
          <span>Claude Code today</span>
          <strong>{glance.claudeComplete ? `${formatCount(glance.claudeTokensToday)} tokens` : "counting…"}</strong>
        </div>
      )}
      <div className="glance__row">
        <span>Baymax chat today</span>
        <strong>{formatCount(glance.baymaxTokensToday)} tokens</strong>
      </div>
    </main>
  );
}
