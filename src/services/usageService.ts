import { invoke, isTauri } from "@tauri-apps/api/core";
import type { Usage } from "./assistantService";

/**
 * The numbers shown in the "Screen time & AI usage" window.
 *
 * The page can only ask for them. Reading Claude Code's log files and adding
 * up is done in the desktop shell (src-tauri/src/claude_usage.rs), which
 * hands over numbers and model names and nothing else.
 */

export interface Tokens {
  /** Replies from the AI (one message of yours can cause many). */
  replies: number;
  /** New text sent to the AI. */
  input: number;
  /** Text the AI wrote, including its thinking. */
  output: number;
  /** Text stored by the AI service for re-use in the same conversation. */
  cacheWrite: number;
  /** Stored text read again. */
  cacheRead: number;
  total: number;
}

export interface ModelTokens {
  model: string;
  tokens: Tokens;
}

export interface ClaudeCodeUsage {
  /** False if Claude Code's log folder does not exist on this PC. */
  found: boolean;
  /** False while the logs are still being read for the first time. */
  complete: boolean;
  /** True if a limit was reached and some logs were left out. */
  partial: boolean;
  lastHour: Tokens;
  today: Tokens;
  /** Today and the six days before it. */
  week: Tokens;
  modelsToday: ModelTokens[];
  secondsSinceLastReply: number | null;
}

export interface AppTime {
  name: string;
  seconds: number;
}

export interface DayTime {
  /** "2026-12-22" */
  date: string;
  seconds: number;
}

export interface ScreenTimeSummary {
  /** False until the user turns screen time on. */
  enabled: boolean;
  todaySeconds: number;
  /** Today's apps, most used first; the rest together as "Other apps". */
  todayApps: AppTime[];
  weekSeconds: number;
  /** The last seven days, oldest first. */
  days: DayTime[];
  /** True if anything at all is stored (so it can be deleted). */
  stored: boolean;
}

export interface AiUsage {
  screenTime: ScreenTimeSummary;
  claudeCode: ClaudeCodeUsage;
  /** Baymax's own chat with Gemini. */
  baymax: Usage;
}

/** What the page can ask of the shell. Nothing else is allowed to it. */
export interface UsageApi {
  /**
   * The current numbers. `null` while the window cannot be seen
   * (minimised): the shell reads nothing then.
   */
  load: () => Promise<AiUsage | null>;
  /** Turns screen time recording on or off. */
  setScreenTime: (enabled: boolean) => Promise<void>;
  /** Deletes all recorded screen time. */
  clearScreenTime: () => Promise<void>;
}

const desktopApi: UsageApi = {
  load: () => invoke<AiUsage | null>("ai_usage"),
  setScreenTime: (enabled) => invoke("screen_time_set_enabled", { enabled }),
  clearScreenTime: () => invoke("screen_time_clear"),
};

/**
 * Where the numbers come from. In the desktop app this is always the shell.
 *
 * Development only: when the page is opened in an ordinary browser there is
 * no native shell, so made-up numbers that grow are used instead. They are
 * not part of the built application.
 */
export async function loadUsageApi(): Promise<UsageApi> {
  if (import.meta.env.DEV && !isTauri()) {
    const { createPreviewUsage } = await import("../usage/previewUsage");
    return createPreviewUsage();
  }
  return desktopApi;
}
