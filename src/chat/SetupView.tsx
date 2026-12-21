import { useState, type FormEvent } from "react";
import { toFailure, type Assistant } from "../services/assistantService";

interface SetupViewProps {
  assistant: Assistant;
  /** Called once a key has been saved. */
  onReady: () => void;
  /** Shown when replacing an existing key, so the user can back out. */
  onCancel?: () => void;
}

/**
 * Shown until the user adds their own Gemini API key. This is where they are
 * told, before anything is sent, exactly what switching the assistant on means.
 */
export function SetupView({ assistant, onReady, onCancel }: SetupViewProps) {
  const [key, setKey] = useState("");
  const [saving, setSaving] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  const save = async (event: FormEvent) => {
    event.preventDefault();
    if (saving) return;
    setSaving(true);
    setProblem(null);
    try {
      await assistant.setKey(key);
      setKey("");
      onReady();
    } catch (error) {
      setProblem(toFailure(error).message);
    } finally {
      setSaving(false);
    }
  };

  return (
    <form className="setup" onSubmit={save}>
      <h1>Chat with Baymax</h1>
      <p>
        To talk, Baymax uses Google's Gemini AI. It stays <strong>off</strong> until you add your own Gemini
        API key.
      </p>

      <h2>Before you switch it on</h2>
      <ul>
        <li>What you type here is sent to Google, together with the earlier messages of the same chat.</li>
        <li>
          On Google's free plan, Google may use those messages to improve its products, and people at Google
          may read them. Do not type passwords or private details.
        </li>
        <li>
          Your key is kept in Windows Credential Manager on this PC, protected by your Windows sign-in. It is
          sent only to Google and is never shown again.
        </li>
        <li>Nothing is sent when you are not chatting. Chats are not saved; only token counts are.</li>
      </ul>

      <h2>Your key</h2>
      <p>
        Get a free key at <span className="setup__address">aistudio.google.com/apikey</span> and paste it
        here.
      </p>
      <label className="field">
        <span className="field__label">Gemini API key</span>
        <input
          type="password"
          value={key}
          onChange={(event) => setKey(event.target.value)}
          autoComplete="off"
          spellCheck={false}
        />
      </label>
      {problem && (
        <p className="problem" role="alert">
          {problem}
        </p>
      )}
      <div className="row">
        <button type="submit" className="button button--primary" disabled={saving || key.trim() === ""}>
          {saving ? "Saving…" : "Save key and start"}
        </button>
        {onCancel && (
          <button type="button" className="button" onClick={onCancel}>
            Cancel
          </button>
        )}
      </div>
    </form>
  );
}
