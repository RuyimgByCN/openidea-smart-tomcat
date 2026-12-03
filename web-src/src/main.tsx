import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { isRunConfigMode } from "./bridge";
import { RunConfigFormApp } from "./components/RunConfigFormApp";
import "./styles.css";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    {isRunConfigMode() ? <RunConfigFormApp /> : <App />}
  </StrictMode>,
);
