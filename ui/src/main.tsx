import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { connect } from "./core/project";
import "./theme.css";
import "./molecule/molecule.css";
import "./panels/panels.css";
import "./spectrum/spectrum.css";
import "./stage/stage.css";
import "./workbench/workbench.css";

const root = document.getElementById("root");
if (root) {
  createRoot(root).render(
    <StrictMode>
      <App />
    </StrictMode>,
  );
}
void connect();
