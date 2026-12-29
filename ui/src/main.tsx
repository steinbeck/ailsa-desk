import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import "./core/appActions";
import "./core/caseActions";
import { openPaths } from "./core/actions";
import { connect } from "./core/project";
import { shell } from "./core/transport";
import { followUpdates } from "./core/updates";
import { noteFault, Safe } from "./parts/Safe";
import "./theme.css";
import "./around/around.css";
import "./around/update.css";
import "./help/help.css";
import "./molecule/molecule.css";
import "./panels/panels.css";
import "./spectrum/spectrum.css";
import "./stage/stage.css";
import "./tour/tour.css";
import "./workbench/workbench.css";
import "./contrast.css";

window.addEventListener("error", e => noteFault(e.error ?? e.message));
window.addEventListener("unhandledrejection", e => noteFault(e.reason));

const root = document.getElementById("root");
if (root) {
  createRoot(root).render(
    <StrictMode>
      <Safe>
        <App />
      </Safe>
    </StrictMode>,
  );
}
// What was handed to the app from outside is opened as soon as the core has said what is open already.
void connect().then(() => {
  shell.onOpen?.(paths => void openPaths(paths));
  followUpdates();
});
