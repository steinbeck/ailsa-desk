/** What speaks against the result, and what would be left if a doubtful correlation were read differently. */
import { useEffect, useMemo, useState } from "react";
import { Reviews } from "../ai/Reviews";
import { act } from "../core/actionList";
import { openBonds, others, settleBonds } from "../core/bondWords";
import { askWhatIf, useChecks } from "../core/checks";
import { request, run } from "../core/client";
import { showPeaks } from "../core/evidence";
import { parseFormula } from "../core/formula";
import { attempt } from "../core/notice";
import { useAll, useProject, useSample } from "../core/project";
import { hover, pick, pickMany, useLit } from "../core/selection";
import { goTo } from "../core/stage";
import type { Blame } from "../generated/Blame";
import type { Check } from "../generated/Check";
import type { Culprit } from "../generated/Culprit";
import type { Left } from "../generated/Left";
import type { Link } from "../generated/Link";
import type { WhatIf } from "../generated/WhatIf";
import { count, type Key, ppm, said, useT } from "../i18n";
import { AssumptionsSection } from "../insight/AssumptionsSection";
import { StabilitySection } from "../insight/StabilitySection";
import { findStability } from "../insight/stability";
import { useConclusion } from "../panels/Conclude";
import { Button } from "../parts";
import "./doubts.css";

export function Doubts() {
  const t = useT();
  const checks = useChecks(s => s.list);
  const nothing = useProject(s => s.live?.state.is === "done" && s.live.state.outcome === "no_solution");
  const links = useAll("link");
  // The list stays while the search is going on, and belongs to the entries before it.
  const old = useProject(s => s.live?.state.is === "searching");
  const conclusion = useConclusion();
  return (
    <div className="scroll doubts">
      {conclusion ? (
        <section aria-labelledby="doubts-review">
          <h2 id="doubts-review">{t("report.review")}</h2>
          <Reviews of={conclusion} />
        </section>
      ) : null}
      {checks.length === 0 ? <p className="soft">{t("doubts.nothing")}</p> : null}
      {nothing ? <WhyNothing /> : null}
      {checks.length > 0 ? (
        <section aria-labelledby="doubts-about">
          <h2 id="doubts-about">{t("doubts.about")}</h2>
          {old ? <p className="attention small">{t("doubts.earlier")}</p> : null}
          <ul className="doubt-list">
            {checks.map(check => (
              <CheckItem key={`${check.kind} ${check.text.en}`} check={check} />
            ))}
          </ul>
          <p className="small soft">{t("doubts.notAConfirmation")}</p>
        </section>
      ) : null}
      <StabilitySection />
      <AssumptionsSection />
      {links.length > 0 ? <WhatIfTable links={links} /> : null}
    </div>
  );
}

function CheckItem({ check }: { check: Check }) {
  const t = useT();
  const searching = useProject(s => [...s.jobs.values()].some(j => j.kind === "search" || j.kind === "stability"));
  return (
    <li className="doubt" data-weight={check.weight}>
      <span className="doubt-weight small">{t(`doubts.${check.weight}`)}</span>
      <div className="doubt-text">
        <p>{said(check.text)}</p>
        {check.next ? <p className="small soft">{said(check.next)}</p> : null}
      </div>
      <span className="doubt-actions">
        {check.kind === "long_range_not_tried" ? (
          <Button small isDisabled={searching} onPress={() => void findStability()}>
            {t(searching ? "doubts.searching" : "doubts.tryLong")}
          </Button>
        ) : null}
        {check.kind === "entries_not_used" ? (
          <Button small onPress={() => void attempt(run("search.set", { engine: "lsd" }))}>
            {t("doubts.useLsd")}
          </Button>
        ) : null}
        {check.kind === "bonds_assumed" ? <OtherBonds atoms={check.refs} /> : null}
        {check.kind === "written_by_hand" ? (
          <Button small onPress={() => act("input.back")}>
            {t("input.back")}
          </Button>
        ) : null}
        {check.refs.length > 0 && check.refs[0] !== "sample" ? (
          <Button
            look="quiet"
            small
            // Peaks without an atom are marked nowhere else than in their spectrum.
            onPress={() => {
              if (check.kind !== "cross_peaks_unexplained") return pickMany(check.refs);
              showPeaks(check.refs);
              goTo("spectra");
            }}
          >
            {t("doubts.show")}
          </Button>
        ) : null}
      </span>
    </li>
  );
}

/** Two answers to an assumption: search the rest as well, or say that it is known. */
function OtherBonds({ atoms }: { atoms: readonly string[] }) {
  const t = useT();
  const all = useAll("atom");
  const formula = parseFormula(useSample()?.formula ?? "");
  const these = all.filter(a => atoms.includes(a.id));
  const [first] = these;
  if (!first || !formula) return null;
  return (
    <>
      <Button small onPress={() => void attempt(openBonds(these, formula, t("guide.bondsReason")))}>
        {t("guide.bondsDo", { what: others(first.element) })}
      </Button>
      <Button look="quiet" small onPress={() => void attempt(settleBonds(these))}>
        {t("atoms.bondsKnown")}
      </Button>
    </>
  );
}

/** More pairs of atoms than this are a list nobody reads. */
const MOST_PAIRS = 8;

/** Looked for at once when nothing fits, because that is then the only question. */
function WhyNothing() {
  const t = useT();
  const problem = useProject(s => s.live?.problem);
  const [blame, setBlame] = useState<Blame | null>(null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: asked again for each problem
  useEffect(() => {
    let current = true;
    setBlame(null);
    void attempt(request<Blame>("blame")).then(b => {
      if (current) setBlame(b);
    });
    return () => {
      current = false;
    };
  }, [problem]);
  return (
    <section aria-labelledby="doubts-blame" aria-busy={!blame}>
      <h2 id="doubts-blame">{t("doubts.blame")}</h2>
      {!blame ? <p className="soft">{t("doubts.blaming")}</p> : null}
      {blame && blame.alone.length > 0 ? (
        <>
          <p>{t("doubts.blameAlone")}</p>
          <Culprits list={blame.alone} />
        </>
      ) : null}
      {blame && blame.alone.length === 0 && blame.together.length > 0 ? (
        <>
          <p>{t("doubts.blameTogether")}</p>
          {blame.together.map(group => (
            <Culprits key={group.map(c => c.id).join()} list={group} />
          ))}
        </>
      ) : null}
      {blame && blame.alone.length === 0 && blame.together.length === 0 && blame.core.length > 0 ? (
        <>
          <p>{t("doubts.blameCore")}</p>
          <Culprits list={blame.core} />
        </>
      ) : null}
      {blame && blame.alone.length + blame.together.length + blame.core.length + blame.atoms.length === 0 ? (
        <p>{t("doubts.blameUnknown")}</p>
      ) : null}
      <Changes
        list={blame?.atoms.filter(a => a.length === 1) ?? []}
        says="doubts.blameAtom"
        more="doubts.blameAtomMore"
      />
      <Changes
        list={blame?.atoms.filter(a => a.length > 1) ?? []}
        says="doubts.blameAtoms"
        more="doubts.blameAtomsMore"
      />
      {blame && !blame.fits && blame.atoms.length === 0 ? (
        <p className="small soft">{t(blame.all_atoms ? "doubts.blameNoAtoms" : "doubts.blameSomeAtoms")}</p>
      ) : null}
    </section>
  );
}

/** Atoms that would have to be something else, alone or two at a time, so that something fits. */
function Changes({ list, says, more }: { list: readonly Culprit[][]; says: Key; more: Key }) {
  const t = useT();
  if (list.length === 0) return null;
  return (
    <>
      <p>{t(says)}</p>
      <ul className="culprits">
        {list.slice(0, MOST_PAIRS).map(atoms => (
          <li key={atoms.map(c => c.text.en).join()}>
            {atoms.map(c => (
              <button key={c.id} type="button" className="plain-link" onClick={() => c.id && pick(c.id)}>
                {said(c.text)}
              </button>
            ))}
          </li>
        ))}
      </ul>
      {list.length > MOST_PAIRS ? <p className="small soft">{t(more, { n: list.length - MOST_PAIRS })}</p> : null}
    </>
  );
}

function Culprits({ list }: { list: readonly Culprit[] }) {
  const t = useT();
  const entities = useProject(s => s.entities);
  const links = list.map(c => c.id).filter((id): id is string => id !== null && entities.get(id)?.type === "link");
  return (
    <ul className="culprits">
      {list.map(c => (
        <li key={c.id ?? c.text.en}>
          {c.id ? (
            <button type="button" className="plain-link" onClick={() => c.id && pick(c.id)}>
              {said(c.text)}
            </button>
          ) : (
            said(c.text)
          )}
          {c.id && links.includes(c.id) ? (
            <Button small onPress={() => void attempt(run("links.set", { links: [c.id as string], status: "held" }))}>
              {t("doubts.hold")}
            </Button>
          ) : null}
        </li>
      ))}
    </ul>
  );
}

const usualMost = (link: Link) => (link.kind === "cosy" ? 3 : 3);
const isUsual = (link: Link) => link.reach === null || link.reach[1] <= usualMost(link);

/** The column that describes how a correlation is read at present. */
function present(link: Link, left: readonly Left[]): Left | undefined {
  if (link.status !== "used") return left.find(l => l.bonds === null);
  return isUsual(link) ? left.find(l => l.bonds === 3) : left.find(l => l.bonds !== null && l.bonds > 3);
}

const NOT_ASKED = { of: undefined, answers: new Map<string, WhatIf>() };

function WhatIfTable({ links }: { links: readonly Link[] }) {
  const t = useT();
  const problem = useProject(s => s.live?.problem);
  const entities = useProject(s => s.entities);
  const lit = useLit();
  const doubtful = useMemo(
    () => links.filter(l => l.kind !== "one_bond" && (l.status === "held" || (l.status === "used" && !isUsual(l)))),
    [links],
  );
  // A correlation picked anywhere else joins the table: any of them may be doubted.
  const asked = links.filter(l => l.kind !== "one_bond" && lit.has(l.id) && l.status === "used" && isUsual(l));
  // One that was changed here stays, so that the change can be looked at and taken back in the same place.
  const [changed, setChanged] = useState<ReadonlySet<string>>(new Set());
  const listed = new Set([...asked.slice(0, 3), ...doubtful].map(l => l.id));
  const shown = links.filter(l => listed.has(l.id) || (changed.has(l.id) && l.status !== "rejected"));
  // Then a text decides what is searched, and none of these numbers is that of now.
  const byHand = useProject(s => s.live?.state.is === "by_hand");
  // The atoms are not those of the substance: there is nothing to count, and the old numbers are about another case.
  const unlike = useProject(s => (s.live?.state.is === "unlike" ? s.live.state.text : null));
  const ids = shown.map(l => l.id).join();
  const [found, setFound] = useState<{ of: string | undefined; answers: ReadonlyMap<string, WhatIf> }>(NOT_ASKED);
  const { answers } = found;
  // Counting takes up to 20 seconds. Until then the numbers are those of earlier entries, and are shown as such.
  const old = found.of !== problem && answers.size > 0;
  useEffect(() => {
    let current = true;
    if (!ids || unlike) return;
    void attempt(askWhatIf(ids.split(","))).then(list => {
      if (current && list) setFound({ of: problem, answers: new Map(list.map(a => [a.link, a])) });
    });
    return () => {
      current = false;
    };
  }, [ids, problem, unlike]);
  const strength = (link: Link) => {
    const peak = link.peak ? entities.get(link.peak) : undefined;
    return peak?.type === "peak" ? peak : null;
  };
  const rows = [...shown].sort((a, b) => (strength(b)?.snr ?? 0) - (strength(a)?.snr ?? 0));
  return (
    <section aria-labelledby="doubts-whatif">
      <h2 id="doubts-whatif">{t("doubts.whatIf")}</h2>
      <p className="small soft">{rows.length > 0 ? t("doubts.whatIfText") : t("doubts.noneHeld")}</p>
      {byHand ? <p className="attention small">{t("doubts.byHand")}</p> : null}
      {unlike ? <p className="attention small">{said(unlike)}</p> : null}
      {old && !unlike ? (
        <p className="attention small" aria-live="polite">
          {t("doubts.counting")}
        </p>
      ) : null}
      {rows.length > 0 && !unlike ? (
        <table className="whatif" aria-busy={old} data-earlier={old || undefined}>
          <thead>
            <tr>
              <th scope="col">{t("doubts.correlation")}</th>
              <th scope="col" className="strength">
                {t("doubts.strength")}
              </th>
              <th scope="col">{t("doubts.usual")}</th>
              <th scope="col">{t("doubts.upTo", { n: 4 })}</th>
              <th scope="col">{t("doubts.notUsed")}</th>
            </tr>
          </thead>
          <tbody>
            {rows.map(link => {
              const peak = strength(link);
              const name = `${link.kind.toUpperCase()} ${peak ? `${ppm(peak.at[1] ?? 0)} / ${ppm(peak.at[0] ?? 0)}` : link.id}`;
              const left = answers.get(link.id)?.left ?? [];
              const now = present(link, left);
              return (
                <tr
                  key={link.id}
                  data-lit={lit.has(link.id) || undefined}
                  onPointerEnter={() => hover(link.id)}
                  onPointerLeave={() => hover(null)}
                >
                  <th scope="row">
                    <button type="button" className="plain-link" onClick={() => pick(link.id)}>
                      {name}
                    </button>
                  </th>
                  <td className="strength">{peak?.snr ? Math.round(peak.snr) : "–"}</td>
                  {[3, 4, null].map(bonds => (
                    <Reading
                      key={String(bonds)}
                      link={link}
                      name={name}
                      bonds={bonds}
                      left={left.find(l => l.bonds === bonds)}
                      now={!byHand && now !== undefined && now.bonds === bonds}
                      onChange={() => setChanged(new Set([...changed, link.id]))}
                      old={old}
                    />
                  ))}
                </tr>
              );
            })}
          </tbody>
        </table>
      ) : null}
    </section>
  );
}

function Reading({
  link,
  name,
  bonds,
  left,
  now,
  old,
  onChange,
}: {
  link: Link;
  name: string;
  bonds: number | null;
  left: Left | undefined;
  now: boolean;
  /** Counted for the entries before the last change. */
  old: boolean;
  onChange: () => void;
}) {
  const t = useT();
  if (!left) return <td className="soft">…</td>;
  // Nothing found by a search that did not end says nothing at all.
  if (!left.complete && left.structures === 0) return <td className="soft">–</td>;
  const number = left.complete ? count(left.structures) : t("doubts.atLeast", { n: left.structures });
  if (old) {
    return (
      <td className="soft">
        {number} <span className="small">{t("doubts.before")}</span>
      </td>
    );
  }
  const reading = bonds === null ? t("doubts.notUsed") : bonds > 3 ? t("doubts.upTo", { n: bonds }) : t("doubts.usual");
  if (now) {
    return (
      <td data-now>
        <strong>{number}</strong> <span className="small soft">{t("doubts.now")}</span>
      </td>
    );
  }
  const least = link.kind === "cosy" ? 3 : 2;
  const change =
    bonds === null
      ? { links: [link.id], status: "held" as const }
      : { links: [link.id], status: "used" as const, reach: [least, bonds] as [number, number] };
  return (
    <td>
      <Button
        look="quiet"
        small
        aria-label={t("doubts.choose", { link: name, reading, n: number })}
        onPress={() => {
          onChange();
          void attempt(run("links.set", change));
        }}
      >
        {number}
      </Button>
    </td>
  );
}
