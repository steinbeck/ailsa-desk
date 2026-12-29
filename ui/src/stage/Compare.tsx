/**
 * Two or three candidates side by side: where they fit, where they do not, which correlations and carbons separate them.
 * Or all of them at once: what they share and what would divide them.
 */
import { useEffect, useState } from "react";
import { Radio, RadioGroup } from "react-aria-components";
import { nameOf, useCandidates } from "../core/candidates";
import { inOrder, useAll, useProject } from "../core/project";
import { hover, pick, useHoverLit, useLit } from "../core/selection";
import type { Atom } from "../generated/Atom";
import type { Candidate } from "../generated/Candidate";
import { ppm, useT } from "../i18n";
import { Behind } from "../insight/Behind";
import { CarbonsCompared } from "../insight/CarbonsCompared";
import { useCompared } from "../insight/compare";
import { IdeaPanel } from "../insight/IdeaPanel";
import { useIdea } from "../insight/idea";
import { JudgeLine } from "../insight/JudgeLine";
import { LinkTable } from "../insight/LinkTable";
import { SharedView } from "../insight/SharedView";
import { Structure } from "../molecule/Structure";

export function Compare() {
  const t = useT();
  const { list, chosen, problem } = useCandidates();
  // Until the search for the present entries has ended, everything here still belongs to those before.
  const stale = useProject(s => problem !== null && s.live?.problem !== problem);
  const items = list?.items ?? [];
  // Without a choice the first two are compared: what separates them is the question that matters most.
  const chosenOnes =
    chosen.length > 0
      ? chosen.map(name => items.find(c => nameOf(c) === name)).filter(c => c !== undefined)
      : items.slice(0, 2);
  const idea = useIdea(s => s.idea);
  const own = idea && idea.verdict !== "other_atoms" ? idea.structure : null;
  const isOwn = (c: Candidate) => own !== null && nameOf(c) === nameOf(own);
  // One's own structure stands beside the candidates unless it is one of those shown already.
  const picked = own && !chosenOnes.some(isOwn) ? [...chosenOnes.slice(0, 2), own] : chosenOnes;
  const total = list?.total ?? 0;
  const [wish, setWish] = useState<"few" | "all" | null>(null);
  // Whoever picks candidates or tests a structure wants to see these.
  const picking = `${chosen.join()} ${own ? nameOf(own) : ""}`;
  // biome-ignore lint/correctness/useExhaustiveDependencies: what is picked decides anew
  useEffect(() => setWish(null), [picking]);
  // With more candidates than the list holds, a pair of them says little.
  const view = total < 2 ? "few" : (wish ?? (chosen.length === 0 && !own && total > items.length ? "all" : "few"));
  const compared = useCompared(view === "few" ? picked : []);
  // One's own structure keeps its name wherever it stands: its place may still be that among earlier candidates.
  const names = picked.map(c => (!isOwn(c) && c.rank > 0 ? t("pair.number", { n: c.rank }) : t("idea.name")));
  const atoms = inOrder(useAll("atom")).filter(a => a.element === "C" && a.shift !== null);
  if (atoms.length === 0) return <p className="empty soft">{t("candidates.chooseTwo")}</p>;
  const of = (c: Candidate, atom: Atom) => c.atoms.find(a => a.id === atom.id) ?? null;
  const spread = (atom: Atom) => {
    const values = picked.map(c => of(c, atom)?.predicted).filter((v): v is number => typeof v === "number");
    return values.length > 1 ? Math.max(...values) - Math.min(...values) : 0;
  };
  const rows = picked.length > 1 ? [...atoms].sort((a, b) => spread(b) - spread(a)) : atoms;
  return (
    <div className="scroll compare" data-stale={stale || undefined}>
      <IdeaPanel />
      {stale ? <p className="attention compare-stale">{t("candidates.stale")}</p> : null}
      {total > 1 ? (
        <div className="compare-view">
          <RadioGroup
            className="segments small"
            aria-label={t("pair.view")}
            orientation="horizontal"
            value={view}
            onChange={v => setWish(v as "few" | "all")}
          >
            <Radio value="few" className="segment segment-radio">
              {t("pair.few")}
            </Radio>
            <Radio value="all" className="segment segment-radio">
              {t("pair.all", { n: total })}
            </Radio>
          </RadioGroup>
        </div>
      ) : null}
      {view === "all" ? <SharedView /> : null}
      {view === "few" ? (
        <>
          {picked.length === 0 ? <p className="soft">{t("candidates.chooseTwo")}</p> : null}
          <div
            className="compare-structures"
            style={{ gridTemplateColumns: `repeat(${picked.length}, minmax(0, 1fr))` }}
          >
            {picked.map((c, i) => (
              <figure key={nameOf(c)}>
                <Structure
                  candidate={c}
                  label={
                    c.rank > 0
                      ? t("candidates.name", { n: c.rank, smiles: c.smiles })
                      : `${t("idea.name")}: ${c.smiles}`
                  }
                  deviations
                  underlaid={new Set(compared?.different[i]?.map(([a, b]) => `${a}-${b}`))}
                  maxScale={1.7}
                />
                <figcaption>
                  <span className={isOwn(c) ? "idea-name small" : "small soft"}>{names[i]}</span>
                  {c.mean !== null ? <strong>{t("candidates.mean", { mean: ppm(c.mean, 1) })}</strong> : null}
                  <CarbonsCompared candidate={c} usual={list?.usual_outside ?? 0} />
                  <Behind candidate={c} />
                  {c.rank > 0 ? <JudgeLine candidate={nameOf(c)} /> : null}
                </figcaption>
              </figure>
            ))}
          </div>
          {compared ? (
            <>
              <p className="small soft compare-halo">{t("pair.halo")}</p>
              <LinkTable compared={compared} names={names} />
            </>
          ) : null}
          {picked.length > 0 ? (
            <table className="compare-table">
              <thead>
                <tr>
                  <th scope="col">{t("compare.observed")}</th>
                  {picked.map(c => (
                    <th scope="col" key={nameOf(c)}>
                      {t("compare.predicted")}
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {rows.map(atom => (
                  <CompareRow
                    key={atom.id}
                    atom={atom}
                    cells={picked.map(c => ({ key: nameOf(c), atom: of(c, atom) }))}
                  />
                ))}
              </tbody>
            </table>
          ) : null}
          {picked.length > 1 ? <p className="small soft compare-note">{t("compare.differs")}</p> : null}
        </>
      ) : null}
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
