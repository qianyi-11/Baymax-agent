import { useState, type FormEvent } from "react";
import { toFailure, type Assistant, type Counts, type Status, type Usage } from "../services/assistantService";

const numbers = new Intl.NumberFormat();
export const formatCount = (value: number) => numbers.format(value);

interface SettingsViewProps {
  assistant: Assistant;
  status: Status;
  onUsage: (usage: Usage) => void;
  onModel: (model: string) => void;
  onReplaceKey: () => void;
  /** Called after the key has been removed (the assistant is now off). */
  onKeyRemoved: () => void;
  onBack: () => void;
}

/** The token meter, the model choice and the API key controls. */
export function SettingsView(props: SettingsViewProps) {
  const { assistant, status, onUsage, onModel, onReplaceKey, onKeyRemoved, onBack } = props;
  const [model, setModel] = useState(status.model);
  const [note, setNote] = useState<string | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [confirmRemove, setConfirmRemove] = useState(false);

  const run = async (action: () => Promise<void>) => {
    setNote(null);
    setProblem(null);
    try {
      await action();
    } catch (error) {
      setProblem(toFailure(error).message);
    }
  };

  const saveModel = (event: FormEvent) => {
    event.preventDefault();
    void run(async () => {
      const saved = await assistant.setModel(model);
      setModel(saved);
      onModel(saved);
      setNote(`Baymax will use ${saved}.`);
    });
  };

  const resetUsage = () =>
    run(async () => {
      onUsage(await assistant.resetUsage());
      setNote("Token counts are back to zero.");
    });

  const removeKey = () =>
    run(async () => {
      await assistant.clearKey();
      onKeyRemoved();
    });

  const { usage } = status;
  const rows: [string, Counts][] = [
    ["This session", usage.session],
    ["Today", usage.today],
    ["All time", usage.allTime],
  ];

  return (
    <div className="settings">
      <section>
        <h2>Token meter</h2>
        <table className="meter">
          <thead>
            <tr>
              <th scope="col"></th>
              <th scope="col">Sent</th>
              <th scope="col">Received</th>
              <th scope="col">Total</th>
              <th scope="col">Requests</th>
            </tr>
          </thead>
          <tbody>
            {rows.map(([label, counts]) => (
              <tr key={label}>
                <th scope="row">{label}</th>
                <td>{formatCount(counts.inputTokens)}</td>
                <td>{formatCount(counts.outputTokens)}</td>
                <td>{formatCount(counts.totalTokens)}</td>
                <td>{formatCount(counts.requests)}</td>
              </tr>
            ))}
          </tbody>
        </table>
        <p className="hint">
          Today is {usage.day}. Counted on this PC from the numbers Google returns with each reply. "Sent" includes the earlier
          messages of the chat, so long chats cost more per message. Google's daily limits reset at midnight
          Pacific time.
        </p>
        <button type="button" className="button" onClick={resetUsage}>
          Reset counts
        </button>
      </section>

      <section>
        <h2>Model</h2>
        <form className="row" onSubmit={saveModel}>
          <input
            className="row__grow"
            value={model}
            onChange={(event) => setModel(event.target.value)}
            list="suggested-models"
            spellCheck={false}
            aria-label="Gemini model name"
          />
          <datalist id="suggested-models">
            {status.suggestedModels.map((name) => (
              <option key={name} value={name} />
            ))}
          </datalist>
          <button type="submit" className="button" disabled={model.trim() === "" || model.trim() === status.model}>
            Use
          </button>
        </form>
        <p className="hint">
          Default: {status.defaultModel}. The "lite" models are faster and lighter. Free limits differ per
          model; Google lists them in AI Studio.
        </p>
      </section>

      <section>
        <h2>API key</h2>
        <p className="hint">A key is saved in Windows Credential Manager on this PC. It is never shown again.</p>
        {confirmRemove ? (
          <div className="row">
            <span className="row__grow">Remove the key and switch the assistant off?</span>
            <button type="button" className="button button--danger" onClick={removeKey}>
              Remove
            </button>
            <button type="button" className="button" onClick={() => setConfirmRemove(false)}>
              Keep
            </button>
          </div>
        ) : (
          <div className="row">
            <button type="button" className="button" onClick={onReplaceKey}>
              Replace key
            </button>
            <button type="button" className="button" onClick={() => setConfirmRemove(true)}>
              Remove key
            </button>
          </div>
        )}
      </section>

      {note && <p className="note">{note}</p>}
      {problem && (
        <p className="problem" role="alert">
          {problem}
        </p>
      )}

      <button type="button" className="button button--primary" onClick={onBack}>
        Back to chat
      </button>
    </div>
  );
}
