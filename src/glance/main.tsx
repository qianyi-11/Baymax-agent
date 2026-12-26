import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { loadGlanceApi } from "../services/glanceService";
import { GlanceApp } from "./GlanceApp";
import "./glance.css";

const root = document.getElementById("root");
if (!root) {
  throw new Error("Root element #root is missing from glance.html");
}

loadGlanceApi().then((api) => {
  createRoot(root).render(
    <StrictMode>
      <GlanceApp api={api} />
    </StrictMode>,
  );
});
