/** Names of the spectra in one picture with their kind of line; a click chooses the one the tools act on. */

import { useAll } from "../core/project";
import type { Spectrum } from "../generated/Spectrum";
import { useT } from "../i18n";
import { STROKES, tellingNames } from "./layers";
import { activate } from "./views";

export function Legend({ spectra, active, areas }: { spectra: readonly Spectrum[]; active: string; areas: boolean }) {
  const t = useT();
  const names = tellingNames(spectra, useAll("source"));
  const order = [...spectra.filter(s => s.id === active), ...spectra.filter(s => s.id !== active)];
  return (
    <fieldset className="legend" aria-label={t("overlay.legend")}>
      {order.map((s, i) => (
        <button
          key={s.id}
          type="button"
          className="legend-entry"
          aria-pressed={s.id === active}
          onClick={() => activate(s.id)}
        >
          <svg width={26} height={12} aria-hidden="true">
            {areas && i > 0 ? (
              <rect x={5} y={1.5} width={16} height={9} rx={4.5} className="legend-area" />
            ) : areas ? (
              <rect x={5} y={1.5} width={16} height={9} rx={4.5} className="legend-line" />
            ) : (
              <path d="M1 6H25" className="legend-line" strokeDasharray={STROKES[i % STROKES.length]?.join(" ")} />
            )}
          </svg>
          <span className="legend-name">{names.get(s.id)}</span>
        </button>
      ))}
    </fieldset>
  );
}
