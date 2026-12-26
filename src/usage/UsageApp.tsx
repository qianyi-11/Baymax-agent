import { useCallback, useEffect, useRef, useState } from "react";
import { formatDuration } from "../services/formatTime";
import type { AiUsage, ScreenTimeSummary, Tokens, UsageApi } from "../services/usageService";

/** How often the numbers are asked for while the window is open. */
const REFRESH_MS = 3_000;
/** Faster while the logs are still being read for the first time. */
const REFRESH_WHILE_READING_MS = 400;
/** Claude Code counts as "active" this long after its newest reply. */
const ACTIVE_SECONDS = 120;

const short = new Intl.NumberFormat("en", { notation: "compact", maximumFractionDigits: 1 });
const full = new Intl.NumberFormat("en");

/** A count short enough to read at a glance; hover shows the exact number. */
function Count({ value }: { value: number }) {
  return <span title={`${full.format(value)} tokens`}>{short.format(value)}</span>;
}

function ago(seconds: number): string {
  if (seconds < 60) return `${seconds} s ago`;
  if (seconds < 3_600) return `${Math.floor(seconds / 60)} min ago`;
  if (seconds < 86_400) return `${Math.floor(seconds / 3_600)} h ago`;
  return `${Math.floor(seconds / 86_400)} d ago`;
}

function Period({ name, tokens }: { name: string; tokens: Tokens }) {
  return (
    <div className="period">
      <div className="period__top">
        <span className="period__name">{name}</span>
        <span className="period__total">
          <Count value={tokens.total} />
        </span>
      </div>
      <div className="period__parts">
        <span>
          written <Count value={tokens.output} />
        </span>
        <span>
          sent <Count value={tokens.input + tokens.cacheWrite} />
        </span>
        <span>
          re-read <Count value={tokens.cacheRead} />
        </span>
        <span>{full.format(tokens.replies)} replies</span>
      </div>
    </div>
  );
}

/** How long "Delete history" waits for the second click that confirms it. */
const CONFIRM_MS = 4_000;

function weekday(date: string): string {
  const day = new Date(`${date}T12:00:00`);
  return Number.isNaN(day.getTime()) ? "" : day.toLocaleDateString("en", { weekday: "short" });
}

interface ScreenTimeProps {
  screen: ScreenTimeSummary;
  onSetEnabled: (enabled: boolean) => void;
  onClear: () => void;
}

/** Screen time: off until turned on; then today's time, apps and the week. */
function ScreenTime({ screen, onSetEnabled, onClear }: ScreenTimeProps) {
  const [confirming, setConfirming] = useState(false);
  const confirmTimer = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(confirmTimer.current), []);

  const clear = () => {
    if (!confirming) {
      setConfirming(true);
      confirmTimer.current = window.setTimeout(() => setConfirming(false), CONFIRM_MS);
      return;
    }
    window.clearTimeout(confirmTimer.current);
    setConfirming(false);
    onClear();
  };

  const hasHistory = screen.stored;
  const longestApp = Math.max(1, ...screen.todayApps.map((app) => app.seconds));
  const longestDay = Math.max(1, ...screen.days.map((day) => day.seconds));

  return (
    <section className="group">
      <header className="group__header">
        <h2>Screen time</h2>
        <span className={screen.enabled ? "status status--active" : "status"}>{screen.enabled ? "Recording" : "Off"}</span>
      </header>

      {!screen.enabled && (
        <div className="period">
          <p className="note">
            Baymax can count how long your screen is on each day and which apps you use most. It records only app names
            (like "Google Chrome") and minutes, never window titles or what is on screen, keeps 7 days on this PC and sends
            nothing anywhere.
          </p>
          <div className="actions">
            <button type="button" className="button button--primary" onClick={() => onSetEnabled(true)}>
              Turn on screen time
            </button>
          </div>
        </div>
      )}

      {(screen.enabled || hasHistory) && (
        <>
          <div className="period">
            <div className="period__top">
              <span className="period__name">Screen on today</span>
              <span className="period__total">{formatDuration(screen.todaySeconds)}</span>
            </div>
            <div className="period__parts">
              <span>last 7 days {formatDuration(screen.weekSeconds)}</span>
              <span>daily average {formatDuration(Math.round(screen.weekSeconds / 7))}</span>
            </div>
            <div className="week" aria-label="Screen time over the last 7 days">
              {screen.days.map((day) => (
                <div key={day.date} className="week__day" title={`${day.date}: ${formatDuration(day.seconds)}`}>
                  <div className="week__bar" style={{ height: `${Math.max(2, Math.round((day.seconds / longestDay) * 40))}px` }} />
                  <span>{weekday(day.date)}</span>
                </div>
              ))}
            </div>
          </div>

          {screen.todayApps.length > 0 ? (
            <ul className="apps" aria-label="Today's apps">
              {screen.todayApps.map((app) => (
                <li key={app.name}>
                  <span className="apps__name">{app.name}</span>
                  <span className="apps__time">{formatDuration(app.seconds)}</span>
                  <span className="apps__bar" style={{ width: `${Math.round((app.seconds / longestApp) * 100)}%` }} />
                </li>
              ))}
            </ul>
          ) : (
            <p className="note">{screen.enabled ? "Nothing yet today. Time is counted every few seconds while the screen is on." : "Nothing recorded today."}</p>
          )}

          <div className="actions">
            {screen.enabled && (
              <button type="button" className="button" onClick={() => onSetEnabled(false)}>
                Turn off
              </button>
            )}
            {hasHistory && (
              <button type="button" className={confirming ? "button button--danger" : "button"} onClick={clear}>
                {confirming ? "Click again to delete" : "Delete history"}
              </button>
            )}
          </div>
        </>
      )}
    </section>
  );
}

interface UsageAppProps {
  api: UsageApi;
}

/**
 * The "Screen time & AI usage" window: screen time (if turned on), Claude
 * Code's tokens (from its log files on this PC) and the tokens Baymax's own
 * chat has used.
 */
export function UsageApp({ api }: UsageAppProps) {
  const [usage, setUsage] = useState<AiUsage | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  /** Asks for fresh numbers at once (after a button was used). */
  const refreshNow = useRef<() => void>(() => {});

  // Ask for the numbers again and again while the window can be seen.
  useEffect(() => {
    let stopped = false;
    let timer: number | undefined;
    let shown = false;

    const refresh = async () => {
      window.clearTimeout(timer);
      if (stopped || document.visibilityState !== "visible") return;
      let reading = false;
      try {
        const next = await api.load();
        if (stopped) return;
        if (next) {
          shown = true;
          setUsage(next);
          setProblem(null);
          reading = next.claudeCode.found && !next.claudeCode.complete;
        } else {
          // The shell read nothing because the window is not on screen yet
          // (or is minimised). Keep what is shown; ask again soon if empty.
          reading = !shown;
        }
      } catch (error) {
        if (stopped) return;
        console.error("[usage]", error);
        setProblem("The numbers could not be read just now. Trying again.");
      }
      timer = window.setTimeout(refresh, reading ? REFRESH_WHILE_READING_MS : REFRESH_MS);
    };

    const onVisibility = () => {
      if (document.visibilityState === "visible") void refresh();
    };
    document.addEventListener("visibilitychange", onVisibility);
    refreshNow.current = () => void refresh();
    void refresh();
    return () => {
      stopped = true;
      window.clearTimeout(timer);
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, [api]);

  const act = useCallback(async (action: () => Promise<void>) => {
    try {
      await action();
    } catch (error) {
      console.error("[usage]", error);
      setProblem("That did not work. Please try again.");
    }
    refreshNow.current();
  }, []);
  const setScreenTime = useCallback((enabled: boolean) => void act(() => api.setScreenTime(enabled)), [act, api]);
  const clearScreenTime = useCallback(() => void act(() => api.clearScreenTime()), [act, api]);

  if (!usage) {
    return (
      <main className="usage usage--centred">
        <p className={problem ? "note note--problem" : "note"}>{problem ?? "Reading…"}</p>
      </main>
    );
  }

  const claude = usage.claudeCode;
  const since = claude.secondsSinceLastReply;
  const active = since !== null && since <= ACTIVE_SECONDS;

  return (
    <main className="usage">
      {problem && <p className="note note--problem">{problem}</p>}

      <ScreenTime screen={usage.screenTime} onSetEnabled={setScreenTime} onClear={clearScreenTime} />

      <section className="group">
        <header className="group__header">
          <h2>Claude Code</h2>
          {claude.found && (
            <span className={active && claude.complete ? "status status--active" : "status"}>
              {!claude.complete ? "Reading logs…" : since === null ? "No use this week" : active ? `Active · ${ago(since)}` : `Last reply ${ago(since)}`}
            </span>
          )}
        </header>

        {!claude.found ? (
          <p className="note">
            Claude Code's logs were not found on this PC. Baymax looks in the <code>.claude\projects</code> folder inside your user
            folder.
          </p>
        ) : (
          <>
            <Period name="Last hour" tokens={claude.lastHour} />
            <Period name="Today" tokens={claude.today} />
            <Period name="Last 7 days" tokens={claude.week} />

            {claude.modelsToday.length > 0 && (
              <table className="models">
                <caption>Today by model</caption>
                <tbody>
                  {claude.modelsToday.map(({ model, tokens }) => (
                    <tr key={model}>
                      <th scope="row">{model}</th>
                      <td>
                        <Count value={tokens.total} />
                      </td>
                      <td>{full.format(tokens.replies)} replies</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
            {claude.partial && (
              <p className="note note--problem">
                The log folder is very large, so some files were left out. The real numbers are higher than shown.
              </p>
            )}
            <p className="note">
              Tokens, counted from Claude Code's own log files on this PC. "Re-read" is earlier conversation the AI reads again
              with each reply; it is usually the largest number and the cheapest kind.
            </p>
          </>
        )}
      </section>

      <section className="group">
        <header className="group__header">
          <h2>Baymax chat (Gemini)</h2>
        </header>
        <div className="period">
          <div className="period__top">
            <span className="period__name">Today</span>
            <span className="period__total">
              <Count value={usage.baymax.today.totalTokens} />
            </span>
          </div>
          <div className="period__parts">
            <span>{full.format(usage.baymax.today.requests)} requests</span>
            <span>
              all time <Count value={usage.baymax.allTime.totalTokens} />
            </span>
          </div>
        </div>
      </section>

      <section className="group">
        <header className="group__header">
          <h2>ChatGPT and Gemini websites</h2>
        </header>
        <p className="note">Not shown. These websites give other programs no way to read your usage.</p>
      </section>

      <p className="note note--foot">Everything here is worked out on this PC. Nothing is sent anywhere.</p>
    </main>
  );
}
