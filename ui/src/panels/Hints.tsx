/** What marked peaks of mass, infrared and UV spectra say. Hints only: the search does not use them. */
import { useEffect, useState } from "react";
import { request } from "../core/client";
import { asOf } from "../core/past";
import { useAll, useProject } from "../core/project";
import { hover, pick, useHoverLit, useLit } from "../core/selection";
import { goTo } from "../core/stage";
import type { Hint } from "../generated/Hint";
import { said, useT } from "../i18n";
import { show, useViews } from "../spectrum/views";

const OTHER = new Set(["mass_spectrum", "infrared", "uv_vis"]);
const UNITS: Record<string, string> = { "1/cm": "cm⁻¹", nm: "nm", "m/z": "" };

export function Hints() {
  const t = useT();
  const spectra = useAll("spectrum");
  const wanted = spectra.some(s => OTHER.has(s.kind));
  const steps = useProject(s => s.steps.length);
  const past = useProject(s => s.past);
  const [hints, setHints] = useState<readonly Hint[]>([]);
  const lit = useLit();
  const near = useHoverLit();
  // biome-ignore lint/correctness/useExhaustiveDependencies: every step may change them
  useEffect(() => {
    if (!wanted) {
      setHints([]);
      return;
    }
    let current = true;
    request<Hint[]>("hints", asOf()).then(
      list => current && setHints(list),
      () => {},
    );
    return () => {
      current = false;
    };
  }, [wanted, steps, past]);
  if (hints.length === 0) return null;
  const label = (id: string) => spectra.find(s => s.id === id)?.label ?? "";
  return (
    <section className="section hints">
      <header>
        <h2>{t("hints.title")}</h2>
      </header>
      <ul className="scroll">
        {hints.map(h => (
          <li key={h.peak}>
            <button
              type="button"
              className="signal-row small"
              data-lit={lit.has(h.peak) || undefined}
              data-near={near.has(h.peak) || undefined}
              onPointerEnter={() => hover(h.peak)}
              onPointerLeave={() => hover(null)}
              onClick={() => {
                pick(h.peak);
                goTo("spectra");
                if (!useViews.getState().shown.includes(h.spectrum)) show(h.spectrum, false);
              }}
            >
              <span className="soft">{label(h.spectrum)}</span>
              <span className="signal-at">
                {h.at.toFixed(h.kind === "mass_spectrum" ? 4 : 0)} {UNITS[h.unit] ?? h.unit}
              </span>
              {h.fits ? <span className="signal-hint soft">{said(h.fits)}</span> : null}
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
}
