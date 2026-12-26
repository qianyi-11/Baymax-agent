import type { GlanceApi } from "../services/glanceService";

/**
 * PREVIEW-ONLY made-up numbers for the hover bubble, used when the page is
 * opened in an ordinary browser during development. Not part of the built app.
 * `?state=off` shows screen time switched off; `?state=reading` and
 * `?state=missing` show Claude Code's logs being read or not found.
 */
export function createPreviewGlance(): GlanceApi {
  const state = new URLSearchParams(window.location.search).get("state") ?? "";
  let calls = 0;
  return {
    load: async () => {
      calls += 1;
      return {
        screenTimeOn: state !== "off",
        screenSecondsToday: 15_120 + calls * 5,
        topApp: { name: "Google Chrome", seconds: 6_240 + calls * 5 },
        claudeTokensToday: state === "missing" ? null : 124_200_000 + calls * 40_000,
        claudeComplete: state !== "reading" || calls > 4,
        baymaxTokensToday: 1_150,
      };
    },
    onShown: () => () => {},
  };
}
