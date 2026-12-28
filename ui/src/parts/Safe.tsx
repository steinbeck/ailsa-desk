/** Keeps a fault in one part of the window from taking the rest with it. The case itself is safe in the core. */
import { Component, type ReactNode } from "react";
import { request } from "../core/client";
import { openDialog } from "../core/stage";
import { tr } from "../i18n";
import { Button } from ".";

/** Says what failed and where, without paths. The core cleans it once more. */
export function noteFault(error: unknown): void {
  const text = error instanceof Error ? `${error.name}: ${error.message}` : String(error);
  const at = error instanceof Error ? (error.stack?.match(/:(\d+:\d+)\)?$/m)?.[1] ?? "") : "";
  request("diagnostics.note", { text: at ? `${text} (at ${at})` : text }).catch(() => {});
}

export class Safe extends Component<{ children: ReactNode }, { failed: boolean }> {
  override state = { failed: false };
  static getDerivedStateFromError() {
    return { failed: true };
  }
  override componentDidCatch(error: unknown) {
    noteFault(error);
  }
  override render() {
    if (!this.state.failed) return this.props.children;
    return (
      <div className="empty" role="alert">
        <p>{tr("fault.text")}</p>
        <p className="choices fault-actions">
          <Button small onPress={() => this.setState({ failed: false })}>
            {tr("fault.again")}
          </Button>
          <Button small look="quiet" onPress={() => openDialog("diagnostics")}>
            {tr("diagnostics.title")}
          </Button>
        </p>
      </div>
    );
  }
}
