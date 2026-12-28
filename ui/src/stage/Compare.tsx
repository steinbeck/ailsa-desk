/** Two or three candidates side by side: where they fit, where they do not, and in which carbons they differ. */
import { useCandidates } from "../core/candidates";
import { inOrder, useAll } from "../core/project";
import { hover, pick, useHoverLit, useLit } from "../core/selection";
import type { Atom } from "../generated/Atom";
import type { Candidate } from "../generated/Candidate";
import { ppm, useT } from "../i18n";
import { IdeaPanel } from "../insight/IdeaPanel";
import { useIdea } from "../insight/idea";
import { Structure } from "../molecule/Structure";

export function Compare() {
  const t = useT();
  const { list, chosen } = useCandidates();
  const items = list?.items ?? [];
  // Without a choice the first two are compared: what separates them is the question that matters most.
  const chosenOnes =
    chosen.length > 0 ? chosen.map(k => items.find(c => c.key === k)).filter(c => c !== undefined) : items.slice(0, 2);
  const idea = useIdea(s => s.idea);
  const own = idea && idea.verdict !== "other_atoms" ? idea.structure : null;
  // One's own structure stands beside the candidates unless it is one of those shown already.
  const picked = own && !chosenOnes.some(c => c.key === own.key) ? [...chosenOnes.slice(0, 2), own] : chosenOnes;
  const atoms = inOrder(useAll("atom")).filter(a => a.element === "C" && a.shift !== null);
  if (atoms.length === 0) return <p className="empty soft">{t("candidates.chooseTwo")}</p>;
  const of = (c: Candidate, atom: Atom) => c.atoms.find(a => a.id === atom.id) ?? null;
  const spread = (atom: Atom) => {
    const values = picked.map(c => of(c, atom)?.predicted).filter((v): v is number => typeof v === "number");
    return values.length > 1 ? Math.max(...values) - Math.min(...values) : 0;
  };
  const rows = picked.length > 1 ? [...atoms].sort((a, b) => spread(b) - spread(a)) : atoms;
  return (
    <div className="scroll compare">
      <IdeaPanel />
      {picked.length === 0 ? <p className="soft">{t("candidates.chooseTwo")}</p> : null}
      <div className="compare-structures" style={{ gridTemplateColumns: `repeat(${picked.length}, minmax(0, 1fr))` }}>
        {picked.map(c => (
          <figure key={c.key}>
            <Structure
              candidate={c}
              label={
                c.rank > 0 ? t("candidates.name", { n: c.rank, smiles: c.smiles }) : `${t("idea.name")}: ${c.smiles}`
              }
              deviations
              maxScale={1.7}
            />
            <figcaption>
              {c.key === own?.key ? <span className="idea-name small">{t("idea.name")}</span> : null}
              {c.mean !== null ? <strong>{t("candidates.mean", { mean: ppm(c.mean, 1) })}</strong> : null}
              {c.outside > 0 ? (
                <span className={c.outside > (list?.usual_outside ?? 0) ? "attention small" : "soft small"}>
                  {t("candidates.outside", { n: c.outside, m: c.compared })}
                </span>
              ) : null}
            </figcaption>
          </figure>
        ))}
      </div>
      {picked.length > 0 ? (
        <table className="compare-table">
          <thead>
            <tr>
              <th scope="col">{t("compare.observed")}</th>
              {picked.map(c => (
                <th scope="col" key={c.key}>
                  {t("compare.predicted")}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {rows.map(atom => (
              <CompareRow key={atom.id} atom={atom} cells={picked.map(c => ({ key: c.key, atom: of(c, atom) }))} />
            ))}
          </tbody>
        </table>
      ) : null}
      {picked.length > 1 ? <p className="small soft compare-note">{t("compare.differs")}</p> : null}
    </div>
  );
}

function CompareRow({
  atom,
  cells,
}: {
  atom: Atom;
  cells: { key: string; atom: Candidate["atoms"][number] | null }[];
}) {
  const lit = useLit().has(atom.id);
  const near = useHoverLit().has(atom.id);
  return (
    <tr
      data-lit={lit || undefined}
      data-near={near || undefined}
      onPointerEnter={() => hover(atom.id)}
      onPointerLeave={() => hover(null)}
    >
      <th scope="row">
        <button type="button" onClick={() => pick(atom.id)}>
          {ppm(atom.shift ?? 0)}
        </button>
      </th>
      {cells.map(({ key, atom: a }) => (
        <td key={key}>
          {a?.predicted != null && a.deviation !== null ? (
            <span className="deviation">
              <span>{ppm(a.predicted, 1)}</span>
              <DeviationBar value={a.deviation} outside={a.outside} />
              <span className={a.outside ? "attention deviation-number" : "deviation-number"}>
                {a.deviation > 0 ? "+" : "−"}
                {ppm(Math.abs(a.deviation), 1)}
              </span>
            </span>
          ) : (
            "–"
          )}
        </td>
      ))}
    </tr>
  );
}

/** The deviation as a length to the left or right of zero; the scale ends at 15 ppm. */
function DeviationBar({ value, outside }: { value: number; outside: boolean }) {
  const length = Math.min(Math.abs(value) / 15, 1) * 38;
  return (
    <svg viewBox="-40 0 80 12" className="deviation-bar" aria-hidden="true">
      <path d="M0 0V12" className="deviation-zero" />
      <rect
        x={value < 0 ? -length : 0}
        y="3"
        width={Math.max(length, 0.8)}
        height="6"
        data-outside={outside || undefined}
      />
    </svg>
  );
}
