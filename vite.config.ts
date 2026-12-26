import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";

/** Actions the dev server can trigger in the pet window. */
const DEV_ACTIONS = ["toggle-armour", "wave", "toggle-sleep", "click"] as const;

/**
 * Development only: `GET /__pet/<action>` on the dev server tells every open
 * pet window to perform that action. Used for testing the animations without
 * a mouse. Not part of the built application.
 *
 * Every request must carry the header `x-pet-dev: 1`. A web page open in a
 * browser on this PC cannot add that header to a request to another origin,
 * so it cannot use these triggers.
 */
function petDevTriggers(): Plugin {
  return {
    name: "pet-dev-triggers",
    apply: "serve",
    configureServer(server) {
      server.middlewares.use("/__pet", (request, response, next) => {
        const headers = (request as { headers?: Record<string, unknown> }).headers ?? {};
        if (headers["x-pet-dev"] === "1") return next();
        response.statusCode = 403;
        response.end("missing x-pet-dev header");
      });
      for (const action of DEV_ACTIONS) {
        server.middlewares.use(`/__pet/${action}`, (_request, response) => {
          server.ws.send({ type: "custom", event: `pet:${action}` });
          response.end("ok");
        });
      }
      // `GET /__pet/chat?do=send&text=hello` drives the chat window the same way.
      server.middlewares.use("/__pet/chat", (request, response) => {
        const address = (request as { url?: string }).url ?? "";
        const query = new URL(address, "http://localhost").searchParams;
        server.ws.send({
          type: "custom",
          event: "chat:do",
          data: { do: query.get("do") ?? "", text: query.get("text") ?? "" },
        });
        response.end("ok");
      });
    },
  };
}

// Tauri expects a fixed dev port and must not have its Rust output watched.
export default defineConfig({
  plugins: [react(), petDevTriggers()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
  build: {
    target: "chrome105", // WebView2 is Chromium-based
    sourcemap: false,
    // Three pages: the pet (index.html), the chat window (chat.html) and the
    // usage window (usage.html). Only the pet's page loads the 3D code.
    rollupOptions: {
      input: { main: "index.html", chat: "chat.html", usage: "usage.html", glance: "glance.html" },
    },
    // Three.js is large but loads from local disk, so one bundle is fine.
    chunkSizeWarningLimit: 1500,
  },
});
