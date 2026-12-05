import { StrictMode, Suspense, lazy } from "react";
import { createRoot } from "react-dom/client";
import { isRunConfigMode } from "./bridge";
import "./styles.css";

const App = lazy(() => import("./App").then((m) => ({ default: m.App })));
const RunConfigFormApp = lazy(() =>
  import("./components/RunConfigFormApp").then((m) => ({ default: m.RunConfigFormApp })),
);

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Suspense fallback={null}>
      {isRunConfigMode() ? <RunConfigFormApp /> : <App />}
    </Suspense>
  </StrictMode>,
);
