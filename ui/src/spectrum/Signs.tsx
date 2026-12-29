/** What the signs of an HSQC mean: which kind of line stands for CH and CH₃, which for CH₂, or that the sign says nothing. */
import type { Spectrum } from "../generated/Spectrum";
import { useT } from "../i18n";

const MANY = "CH, CH₃";
const TWO = "CH₂";

/** In words, for the panel beside the spectrum. Null for spectra in which nobody asks. */
export function useEditing(spectrum: Spectrum, chUp: boolean | null): { short: string; long: string } | null {
  const t = useT();
  if (spectrum.kind !== "hsqc" && spectrum.kind !== "hmqc") return null;
  if (spectrum.edited === null) return { short: t("spectra.editedUnknown"), long: t("spectra.editedUnknownWhy") };
  if (!spectrum.edited) return { short: t("spectra.notEdited"), long: t("spectra.notEditedWhy") };
  if (chUp === null) return { short: t("spectra.edited"), long: t("spectra.editedUnsure") };
  const [solid, broken] = chUp ? [MANY, TWO] : [TWO, MANY];
  return { short: t("spectra.edited"), long: t("spectra.editedHow", { solid, broken }) };
}

export function Signs({ spectrum, chUp }: { spectrum: Spectrum; chUp: boolean | null }) {
  const said = useEditing(spectrum, chUp);
  if (!said) return null;
  if (!spectrum.edited || chUp === null) {
    return (
      <span className="small soft" title={said.long}>
        {said.short}
      </span>
    );
  }
  return (
    <span className="signs small" role="img" aria-label={said.long} title={said.long}>
      <Sign up name={chUp ? MANY : TWO} />
      <Sign up={false} name={chUp ? TWO : MANY} />
    </span>
  );
}

/** A small contour as the map draws it: solid for positive signals, broken for negative ones, in their colours. */
function Sign({ up, name }: { up: boolean; name: string }) {
  return (
    <span className={up ? "sign" : "sign sign-down"} aria-hidden="true">
      <svg width={18} height={12} role="presentation">
        <ellipse cx={9} cy={6} rx={8} ry={5} />
        <ellipse cx={9} cy={6} rx={4} ry={2.4} />
      </svg>
      {name}
    </span>
  );
}
