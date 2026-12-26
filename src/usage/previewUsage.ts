import type { AiUsage, ScreenTimeSummary, Tokens, UsageApi } from "../services/usageService";

/**
 * PREVIEW-ONLY made-up numbers for the usage window.
 *
 * Used when the page is opened in an ordinary browser during development,
 * where there is no native shell. Reads nothing from this PC and is not part
 * of the built application.
 *
 * Add `?state=missing`, `?state=reading`, `?state=empty`, `?state=partial` or `?state=error`
 * to the address to see the other states, and `&screen=off` to start with
 * screen time switched off.
 */
export function createPreviewUsage(): UsageApi {
  const query = new URLSearchParams(window.location.search);
  const state = query.get("state") ?? "";
  let screenOn = query.get("screen") !== "off";
  let cleared = false;
  let calls = 0;

  const screenTime = (): ScreenTimeSummary => {
    const grow = cleared ? 0 : calls * 5;
    const apps = cleared
      ? []
      : [
          { name: "Google Chrome", seconds: 6_240 + grow },
          { name: "Visual Studio Code", seconds: 4_810 },
          { name: "Windows Terminal", seconds: 1_920 },
          { name: "Microsoft Teams", seconds: 1_180 },
          { name: "Spotify", seconds: 420 },
          { name: "Other apps", seconds: 260 },
        ];
    const todaySeconds = apps.reduce((sum, app) => sum + app.seconds, 0);
    const past = cleared ? [0, 0, 0, 0, 0, 0] : [21_600, 25_900, 9_800, 0, 28_400, 23_100];
    const days = ["2026-12-16", "2026-12-17", "2026-12-18", "2026-12-19", "2026-12-20", "2026-12-21", "2026-12-22"].map(
      (date, index) => ({ date, seconds: index < 6 ? past[index] : todaySeconds }),
    );
    return {
      enabled: screenOn,
      todaySeconds,
      todayApps: apps,
      weekSeconds: days.reduce((sum, day) => sum + day.seconds, 0),
      days,
      stored: !cleared,
    };
  };

  const tokens = (replies: number, output: number): Tokens => {
    const input = replies * 3;
    const cacheWrite = replies * 2_400;
    const cacheRead = replies * 310_000;
    return { replies, input, output, cacheWrite, cacheRead, total: input + output + cacheWrite + cacheRead };
  };
  const none = tokens(0, 0);

  const load = async (): Promise<AiUsage> => {
    calls += 1;
    if (state === "error") throw new Error("preview: could not read");
    const baymax = {
      session: { requests: 2, inputTokens: 410, outputTokens: 48, totalTokens: 458 },
      today: { requests: 5, inputTokens: 1_020, outputTokens: 130, totalTokens: 1_150 },
      allTime: { requests: 41, inputTokens: 9_800, outputTokens: 1_260, totalTokens: 11_060 },
      day: "2026-12-21",
    };
    if (state === "missing") {
      return {
        screenTime: screenTime(),
        claudeCode: { found: false, complete: false, partial: false, lastHour: none, today: none, week: none, modelsToday: [], secondsSinceLastReply: null },
        baymax,
      };
    }
    if (state === "empty") {
      return {
        screenTime: screenTime(),
        claudeCode: { found: true, complete: true, partial: false, lastHour: none, today: none, week: none, modelsToday: [], secondsSinceLastReply: null },
        baymax: { ...baymax, session: baymax.session, today: { requests: 0, inputTokens: 0, outputTokens: 0, totalTokens: 0 } },
      };
    }
    // A new reply every other refresh, so the numbers can be seen moving.
    const extra = Math.floor(calls / 2);
    const opus = tokens(212 + extra, 96_400 + extra * 640);
    const haiku = tokens(31, 4_100);
    const today = tokens(opus.replies + haiku.replies, opus.output + haiku.output);
    return {
      screenTime: screenTime(),
      claudeCode: {
        found: true,
        complete: state === "reading" ? calls > 6 : true,
        partial: state === "partial",
        lastHour: tokens(38 + extra, 17_300 + extra * 640),
        today,
        week: tokens(1_904 + extra, 1_212_000 + extra * 640),
        modelsToday: [
          { model: "claude-opus-5-5", tokens: opus },
          { model: "claude-haiku-5-5", tokens: haiku },
        ],
        secondsSinceLastReply: calls % 2 === 0 ? 2 : 5,
      },
      baymax,
    };
  };

  return {
    load,
    setScreenTime: async (enabled) => {
      screenOn = enabled;
    },
    clearScreenTime: async () => {
      cleared = true;
    },
  };
}
