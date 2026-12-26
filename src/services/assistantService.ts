import { invoke, isTauri } from "@tauri-apps/api/core";

/**
 * The chat page's only link to the AI assistant.
 *
 * The page never talks to Google itself. It hands a message to the native
 * shell (src-tauri/src/assistant.rs), which makes the request and hands back
 * plain text. The API key goes one way only: from the user, through
 * `setKey`, into Windows Credential Manager. No call returns it.
 */

/** Token counts, as kept by the native shell (src-tauri/src/usage.rs). */
export interface Counts {
  /** Calls made to the AI service. */
  requests: number;
  /** Tokens sent: the message, the conversation so far and the instructions. */
  inputTokens: number;
  /** Tokens received: the reply and any thinking the model did. */
  outputTokens: number;
  totalTokens: number;
}

export interface Usage {
  /** Since the app was started. */
  session: Counts;
  today: Counts;
  allTime: Counts;
  /** The local date "today" refers to, e.g. "2026-12-21". */
  day: string;
}

export interface Status {
  /** Whether an API key is saved. The assistant is off without one. */
  hasKey: boolean;
  model: string;
  defaultModel: string;
  suggestedModels: string[];
  usage: Usage;
}

export interface Answer {
  text: string;
  /** What Baymax did while answering, e.g. "Waved". */
  actions: string[];
  usage: Usage;
}

/** Why something could not be done, in words for the user. */
export interface Failure {
  /** e.g. "bad_key", "no_key", "rate_limited", "offline", "slow", "busy", "cancelled". */
  kind: string;
  message: string;
}

export interface Assistant {
  status(): Promise<Status>;
  setKey(key: string): Promise<void>;
  clearKey(): Promise<void>;
  setModel(model: string): Promise<string>;
  send(message: string): Promise<Answer>;
  /** Stops waiting for the answer on its way. The chat so far is kept. */
  cancel(): Promise<void>;
  newChat(): Promise<void>;
  resetUsage(): Promise<Usage>;
}

/** Turns whatever was thrown into a `Failure`. */
export function toFailure(error: unknown): Failure {
  if (typeof error === "object" && error !== null) {
    const { kind, message } = error as Partial<Failure>;
    if (typeof kind === "string" && typeof message === "string") return { kind, message };
  }
  console.error("[assistant]", error);
  return { kind: "service", message: "Something went wrong. Please try again." };
}

const desktopAssistant: Assistant = {
  status: () => invoke<Status>("assistant_status"),
  setKey: (key) => invoke<void>("assistant_set_key", { key }),
  clearKey: () => invoke<void>("assistant_clear_key"),
  setModel: (model) => invoke<string>("assistant_set_model", { model }),
  send: (message) => invoke<Answer>("assistant_send", { message }),
  cancel: () => invoke<void>("assistant_cancel"),
  newChat: () => invoke<void>("assistant_new_chat"),
  resetUsage: () => invoke<Usage>("assistant_reset_usage"),
};

/**
 * The assistant to use. In the desktop app this is always the real one.
 *
 * Development only: when the chat page is opened in an ordinary browser there
 * is no native shell, so a stand-in that answers from a script is loaded
 * instead. It is not part of the built application.
 */
export async function loadAssistant(): Promise<Assistant> {
  if (import.meta.env.DEV && !isTauri()) {
    const { createPreviewAssistant } = await import("../chat/previewAssistant");
    return createPreviewAssistant();
  }
  return desktopAssistant;
}
