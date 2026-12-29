/** What the log says about new versions, so that a search nobody asked for leaves a trace when it fails. */
import type { UpdateState } from "../../../ui/src/core/transport.ts";

/** Null: nothing worth a line. */
export function lineFor(state: UpdateState): string | null {
  if (state.kind !== "failed") return null;
  const detail = state.detail.replace(/\s+/g, " ").slice(0, 300);
  return `no new version (${state.why}): ${detail}`;
}
