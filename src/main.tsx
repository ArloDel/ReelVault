import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import App from "./App";
import { databaseStatus, getSettings } from "./lib/api";
import { language } from "./lib/i18n";
import { applyAtStart } from "./lib/preferences";
import "./index.css";

// Without a database there are no settings, and StartupGate explains why.
await databaseStatus()
  .then(getSettings)
  .then(applyAtStart)
  .catch(() => {});
document.documentElement.lang = language;

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <QueryClientProvider client={new QueryClient()}>
      <App />
    </QueryClientProvider>
  </StrictMode>,
);
