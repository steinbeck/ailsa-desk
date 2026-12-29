/** What a mean deviation covers: how many carbons were compared, and how many of these are off. It always stands beside it. */
import type { Candidate } from "../generated/Candidate";
import { useT } from "../i18n";

export function CarbonsCompared({ candidate, usual }: { candidate: Candidate; usual: number }) {
  const t = useT();
  const { outside: n, compared: m } = candidate;
  const all = candidate.atoms.filter(a => a.element === "C").length;
  if (candidate.mean === null) return null;
  return (
    <>
      {m < all ? <span className="attention small">{t("compared.some", { n: m, m: all })}</span> : null}
      <span className={n > usual ? "attention small" : "soft small"}>
        {n > 0 ? t("candidates.outside", { n, m }) : t("compared.inside", { m })}
      </span>
    </>
  );
}
