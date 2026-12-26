import type { Answer, Assistant, Counts, Failure, Status, Usage } from "../services/assistantService";

/**
 * PREVIEW-ONLY stand-in for the assistant.
 *
 * Used when the chat page is opened in an ordinary browser during
 * development, where there is no native shell and no AI. It answers from a
 * small script so the page's layout and behaviour can be checked. It never
 * touches the network and is not part of the built application.
 *
 * Words it reacts to: "wave", "armour", "html", "long", "limit", "offline",
 * "badkey", "blocked", "slow" (answers after 8 seconds), "timeout".
 */
export function createPreviewAssistant(): Assistant {
  let hasKey = false;
  let model = "gemini-3.8-flash";
  const zero = (): Counts => ({ requests: 0, inputTokens: 0, outputTokens: 0, totalTokens: 0 });
  const usage: Usage = { session: zero(), today: zero(), allTime: zero(), day: "2026-12-21" };

  const spend = (input: number, output: number) => {
    for (const counts of [usage.session, usage.today, usage.allTime]) {
      counts.requests += 1;
      counts.inputTokens += input;
      counts.outputTokens += output;
      counts.totalTokens += input + output;
    }
  };
  const snapshot = (): Usage => structuredClone(usage);
  const fail = (kind: string, message: string): Failure => ({ kind, message });
  const pause = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

  return {
    async status(): Promise<Status> {
      return {
        hasKey,
        model,
        defaultModel: "gemini-3.8-flash",
        suggestedModels: ["gemini-3.8-flash", "gemini-3.5-flash-lite", "gemini-3.1-flash-lite"],
        usage: snapshot(),
      };
    },
    async setKey(key) {
      if (key.trim().length < 20 || /\s/.test(key.trim())) {
        throw fail("bad_key", "That does not look like an API key. Copy the whole key, with no spaces.");
      }
      hasKey = true;
    },
    async clearKey() {
      hasKey = false;
    },
    async setModel(next) {
      if (!/^[a-z][a-z0-9.-]{0,63}$/.test(next.trim())) {
        throw fail("model_not_found", "Model names look like gemini-3.8-flash: small letters, numbers, dots and dashes.");
      }
      model = next.trim();
      return model;
    },
    async send(message): Promise<Answer> {
      const text = message.toLowerCase();
      await pause(text.includes("slow") ? 8000 : 700);
      if (!hasKey) throw fail("no_key", "Add your Gemini API key in Settings first.");
      if (text.includes("timeout")) {
        throw fail("slow", 'Google did not answer within 90 seconds. Try again. If it keeps happening, pick a "lite" model in Settings; they answer faster.');
      }
      if (text.includes("limit")) {
        throw fail("rate_limited", "The Gemini usage limit has been reached for now. Try again in a minute. Daily limits reset at midnight Pacific time.");
      }
      if (text.includes("offline")) throw fail("offline", "Could not reach Google. Check the internet connection.");
      if (text.includes("badkey")) throw fail("bad_key", "Google did not accept the API key. Open Settings and enter it again.");
      if (text.includes("blocked")) throw fail("blocked", "Google's safety filter did not allow a reply (safety).");

      spend(180 + message.length, 24);
      if (text.includes("html")) {
        return {
          text: 'This must show as plain text: <b>bold</b> <img src=x onerror="document.title=\'HACKED\'"> <script>document.title="HACKED"</script>',
          actions: [],
          usage: snapshot(),
        };
      }
      if (text.includes("wave")) return { text: "Hello. I am waving at you.", actions: ["Waved"], usage: snapshot() };
      if (text.includes("armour")) {
        return { text: "My armour is on. I am also a little bigger now.", actions: ["Armour on", "Size: Large"], usage: snapshot() };
      }
      if (text.includes("long")) {
        return { text: Array.from({ length: 12 }, (_, i) => `Line ${i + 1}: this is a longer reply to test scrolling.`).join("\n"), actions: [], usage: snapshot() };
      }
      return { text: "Hello. I am Baymax, your personal companion. (Preview reply.)", actions: [], usage: snapshot() };
    },
    async cancel() {},
    async newChat() {},
    async resetUsage() {
      Object.assign(usage, { session: zero(), today: zero(), allTime: zero() });
      return snapshot();
    },
  };
}
