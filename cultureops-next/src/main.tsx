import React from "react";
import { createRoot } from "react-dom/client";
import { App } from "./app/App.tsx";
import { createCultureOpsRuntime } from "./app/bootstrap/create-runtime.ts";

const rootElement = document.getElementById("root");

if (!rootElement) {
  throw new Error('CultureOps Next: missing required "#root" mount element.');
}

const runtime = createCultureOpsRuntime(import.meta.env);

createRoot(rootElement).render(
  <React.StrictMode>
    <App runtime={runtime} />
  </React.StrictMode>,
);
