/** The number the order of the candidates follows: how much worse all shifts together fit than with the first. */
import { behind } from "../core/candidates";
import type { Candidate } from "../generated/Candidate";
import { useT } from "../i18n";

export function Behind({ candidate }: { candidate: Candidate }) {
  const t = useT();
  const n = behind(candidate);
  return n === null ? null : <p className="soft candidate-behind">{t("candidates.behind", { n })}</p>;
}
