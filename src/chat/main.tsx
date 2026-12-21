import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { loadAssistant } from "../services/assistantService";
import { ChatApp } from "./ChatApp";
import "./chat.css";

const root = document.getElementById("root");
if (!root) {
  throw new Error("Root element #root is missing from chat.html");
}

// The page's own menu (Back, Refresh, ...) is not needed. Text boxes keep
// theirs, so the key can be pasted with the mouse.
window.addEventListener("contextmenu", (event) => {
  const target = event.target;
  if (!(target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement)) {
    event.preventDefault();
  }
});

loadAssistant().then(async (assistant) => {
  // A page that has just loaded shows an empty chat, so the shell must
  // remember an empty chat too. Otherwise earlier messages the user can no
  // longer see would still be sent along with the next one.
  await assistant.newChat().catch(() => {});

  createRoot(root).render(
    <StrictMode>
      <ChatApp assistant={assistant} />
    </StrictMode>,
  );
});
