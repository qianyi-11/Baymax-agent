import { useCallback, useEffect, useRef, useState, type FormEvent, type KeyboardEvent } from "react";
import { toFailure, type Assistant, type Status, type Usage } from "../services/assistantService";
import { formatCount, SettingsView } from "./SettingsView";
import { SetupView } from "./SetupView";

/** Matches MAX_MESSAGE_CHARS in src-tauri/src/assistant.rs. */
const MAX_MESSAGE_CHARS = 4000;

interface Message {
  id: number;
  from: "user" | "baymax" | "problem";
  /** Always shown as plain text, never as HTML. */
  text: string;
  /** What Baymax did while answering, e.g. "Waved". */
  actions?: string[];
  /** For problems: what kind, so the right next step can be offered. */
  kind?: string;
}

type View = "chat" | "settings" | "replace-key";

/**
 * The chat window: talk to Baymax, see what he did, and watch the token meter.
 *
 * Until the user adds an API key the only thing shown is the setup screen,
 * which explains what switching the assistant on means.
 */
export function ChatApp({ assistant }: { assistant: Assistant }) {
  const [status, setStatus] = useState<Status | null>(null);
  const [loadProblem, setLoadProblem] = useState<string | null>(null);
  const [view, setView] = useState<View>("chat");
  const [messages, setMessages] = useState<Message[]>([]);
  const [draft, setDraft] = useState("");
  const [sending, setSending] = useState(false);
  const nextId = useRef(1);
  const listEnd = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLTextAreaElement>(null);
  const sendingRef = useRef(false);
  /** Goes up whenever the chat is cleared, so a late answer is not shown in the new one. */
  const chatNumber = useRef(0);

  const refresh = useCallback(async () => {
    try {
      setStatus(await assistant.status());
      setLoadProblem(null);
    } catch (error) {
      setLoadProblem(toFailure(error).message);
    }
  }, [assistant]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  // Keep the newest message in view.
  useEffect(() => {
    listEnd.current?.scrollIntoView({ block: "end" });
  }, [messages, sending]);

  const add = useCallback((message: Omit<Message, "id">) => {
    setMessages((current) => [...current, { ...message, id: nextId.current++ }]);
  }, []);

  const setUsage = useCallback((usage: Usage) => {
    setStatus((current) => (current ? { ...current, usage } : current));
  }, []);

  const send = useCallback(
    async (text: string) => {
      const message = text.trim();
      if (message === "" || sendingRef.current) return;
      sendingRef.current = true;
      setSending(true);
      setDraft("");
      add({ from: "user", text: message });
      const chat = chatNumber.current;
      try {
        const answer = await assistant.send(message);
        if (chat === chatNumber.current) add({ from: "baymax", text: answer.text, actions: answer.actions });
        setUsage(answer.usage);
      } catch (error) {
        const failure = toFailure(error);
        if (chat === chatNumber.current && failure.kind !== "cancelled") {
          add({ from: "problem", text: failure.message, kind: failure.kind });
        }
        // A failed request can still have cost tokens; show the true numbers.
        void refresh();
      } finally {
        sendingRef.current = false;
        setSending(false);
        input.current?.focus();
      }
    },
    [assistant, add, setUsage, refresh],
  );

  const newChat = useCallback(async () => {
    if (sendingRef.current) return;
    try {
      await assistant.newChat();
      chatNumber.current += 1;
      setMessages([]);
    } catch (error) {
      add({ from: "problem", text: toFailure(error).message });
    }
    input.current?.focus();
  }, [assistant, add]);

  // Development aid: lets the chat be driven without a keyboard
  // (GET /__pet/chat?do=... on the dev server, see vite.config.ts).
  useEffect(() => {
    const hot = import.meta.hot;
    if (!hot) return;
    const handle = async (data: { do?: string; text?: string }) => {
      const text = data.text ?? "";
      if (data.do === "send") await send(text);
      if (data.do === "new-chat") await newChat();
      if (data.do === "view") setView(text === "settings" ? "settings" : "chat");
      if (data.do === "clear-key") await assistant.clearKey().then(refresh, (error) => console.error(error));
      if (data.do === "set-model") await assistant.setModel(text).then(refresh, (error) => console.error(error));
      if (data.do === "reset-usage") await assistant.resetUsage().then(refresh, (error) => console.error(error));
    };
    hot.on("chat:do", handle);
    return () => hot.off("chat:do", handle);
  }, [assistant, send, newChat, refresh]);

  const submit = (event: FormEvent) => {
    event.preventDefault();
    void send(draft);
  };

  const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    // Enter sends; Shift+Enter makes a new line. Ignore Enter while an input
    // method (e.g. for Chinese) is still composing a character.
    if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) {
      event.preventDefault();
      void send(draft);
    }
  };

  if (!status) {
    return (
      <main className="chat chat--centred">
        {loadProblem ? <p className="problem">{loadProblem}</p> : <p className="hint">Starting…</p>}
      </main>
    );
  }

  if (!status.hasKey || view === "replace-key") {
    return (
      <main className="chat">
        <SetupView
          assistant={assistant}
          onReady={() => {
            setView("chat");
            void refresh();
          }}
          onCancel={status.hasKey ? () => setView("settings") : undefined}
        />
      </main>
    );
  }

  if (view === "settings") {
    return (
      <main className="chat">
        <header className="chat__bar">
          <span className="chat__title">Settings</span>
        </header>
        <SettingsView
          assistant={assistant}
          status={status}
          onUsage={setUsage}
          onModel={(model) => setStatus((current) => (current ? { ...current, model } : current))}
          onReplaceKey={() => setView("replace-key")}
          onKeyRemoved={() => {
            chatNumber.current += 1;
            setMessages([]);
            setView("chat");
            void refresh();
          }}
          onBack={() => setView("chat")}
        />
      </main>
    );
  }

  const { session, today } = status.usage;

  return (
    <main className="chat">
      <header className="chat__bar">
        <span className="chat__title">Baymax</span>
        <button type="button" className="button button--quiet" onClick={newChat} disabled={sending || messages.length === 0}>
          New chat
        </button>
        <button type="button" className="button button--quiet" onClick={() => setView("settings")}>
          Settings
        </button>
      </header>

      <div className="chat__messages" aria-live="polite">
        {messages.length === 0 && (
          <p className="chat__empty">
            Hello. I am Baymax, your personal companion.
            <br />
            Say hello, or ask me to wave, sleep, put my armour on or change size.
          </p>
        )}
        {messages.map((message) => (
          <div key={message.id} className={`bubble bubble--${message.from}`}>
            <p className="bubble__text">{message.text}</p>
            {message.actions && message.actions.length > 0 && (
              <ul className="bubble__actions" aria-label="What Baymax did">
                {message.actions.map((action, index) => (
                  <li key={index}>{action}</li>
                ))}
              </ul>
            )}
            {(message.kind === "bad_key" || message.kind === "model_not_found") && (
              <button type="button" className="button" onClick={() => setView("settings")}>
                Open Settings
              </button>
            )}
          </div>
        ))}
        {sending && <div className="bubble bubble--baymax bubble--thinking">Baymax is thinking…</div>}
        <div ref={listEnd} />
      </div>

      <form className="chat__composer" onSubmit={submit}>
        <textarea
          ref={input}
          value={draft}
          onChange={(event) => setDraft(event.target.value)}
          onKeyDown={onKeyDown}
          maxLength={MAX_MESSAGE_CHARS}
          rows={2}
          placeholder="Type a message…"
          aria-label="Message to Baymax"
          autoFocus
        />
        <button type="submit" className="button button--primary" disabled={sending || draft.trim() === ""}>
          Send
        </button>
      </form>

      <button type="button" className="chat__meter" onClick={() => setView("settings")} title="Open the token meter">
        Tokens: this session {formatCount(session.totalTokens)} · today {formatCount(today.totalTokens)} (
        {formatCount(today.requests)} {today.requests === 1 ? "request" : "requests"})
      </button>
    </main>
  );
}
