import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { loadUsageApi } from "../services/usageService";
import { UsageApp } from "./UsageApp";
import "./usage.css";

const root = document.getElementById("root");
if (!root) {
  throw new Error("Root element #root is missing from usage.html");
}

// The page's own menu (Back, Refresh, ...) is not needed here.
window.addEventListener("contextmenu", (event) => event.preventDefault());

loadUsageApi().then((api) => {
  createRoot(root).render(
    <StrictMode>
      <UsageApp api={api} />
    </StrictMode>,
  );
});
