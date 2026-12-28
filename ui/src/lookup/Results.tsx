/** What was found: the list, and one compound line by line. */
import { useMemo, useState } from "react";
import { ListBox, ListBoxItem, Text } from "react-aria-components";
import { hydrogensName, prettyFormula } from "../core/formula";
import type { LookupAnswer } from "../generated/LookupAnswer";
import type { LookupHit } from "../generated/LookupHit";
import type { LookupReference } from "../generated/LookupReference";
import type { LookupSignal } from "../generated/LookupSignal";
import type { LookupSource } from "../generated/LookupSource";
import { ppm, useT } from "../i18n";
import { Structure } from "../molecule/Structure";
import { Link } from "./Database";
import { type Family, families, paired, useLookup } from "./state";

export function Results({ predictor }: { predictor: string | null }) {
  const t = useT();
  const { answer, searching, chosen } = useLookup();
  if (searching || !answer) {
    return (
      <p className="lookup-before soft" role="status">
        {searching ? t("lookup.searching") : t("lookup.before")}
      </p>
    );
  }
  const { hits } = answer.found;
  const family = families(hits).find(f => f.hit.id === chosen);
  return (
    <div className="lookup-results">
      <div className="lookup-list">
        <Summary answer={answer} />
        {hits.length > 0 ? <Compounds hits={hits} /> : null}
      </div>
      {family ? <Detail key={family.hit.id} family={family} predictor={predictor} /> : null}
    </div>
  );
}

function Summary({ answer }: { answer: LookupAnswer }) {
  const t = useT();
  const { compared, without_shifts, hits } = answer.found;
  const formula = answer.formula ? prettyFormula(answer.formula) : null;
  const signals = hits[0]?.lines.length ?? 0;
  const most = Math.max(0, ...hits.map(paired));
  const sentences: string[] = [];
  if (compared > 0) {
    sentences.push(
      `${formula ? t("lookup.comparedFormula", { n: compared, formula }) : t("lookup.compared", { n: compared })}.`,
    );
  }
  if (without_shifts > 0) sentences.push(t("lookup.withoutShifts", { n: without_shifts }));
  if (compared > hits.length && hits.length > 0) sentences.push(t("lookup.best", { n: families(hits).length }));
  return (
    <div className="lookup-summary small" role="status">
      <p>{sentences.join(" ")}</p>
      {compared + without_shifts === 0 && formula ? <p>{t("lookup.noFormula", { formula })}</p> : null}
      {hits.length === 0 && compared > 0 ? <p>{t("lookup.nothing")}</p> : null}
      {hits.length > 0 && most < signals * 0.7 ? (
        <p className="attention">{t("lookup.poor", { n: most, m: signals })}</p>
      ) : null}
      {hits.some(h => h.source === "coconut") ? <p className="soft">{t("lookup.predictedNote")}</p> : null}
      {answer.noted ? <p className="soft">{t("lookup.noted")}</p> : null}
    </div>
  );
}

function Compounds({ hits }: { hits: readonly LookupHit[] }) {
  const t = useT();
  const chosen = useLookup(s => s.chosen);
  const list = useMemo(() => families(hits), [hits]);
  return (
    <ListBox
      aria-label={t("lookup.results")}
      className="scroll lookup-compounds"
      items={list.map(family => ({ id: family.hit.id, family }))}
      selectionMode="single"
      selectionBehavior="replace"
      disallowEmptySelection
      selectedKeys={chosen === null ? [] : [chosen]}
      onSelectionChange={keys => {
        const [id] = [...(keys as Set<number>)];
        if (id !== undefined) useLookup.setState({ chosen: id });
      }}
    >
      {({ family }) => <Compound family={family} />}
    </ListBox>
  );
}

function useName(hit: LookupHit): string {
  const t = useT();
  return hit.name || t("lookup.unnamed");
}

/** Solid for measured, dashed for predicted: the kind of line tells certainty, as everywhere in the app. */
function Kind({ source }: { source: LookupSource }) {
  const t = useT();
  return (
    <span className="lookup-kind small" data-source={source}>
      {t(source === "nmrshiftdb" ? "lookup.measured" : "lookup.predicted")}
    </span>
  );
}

function Compound({ family: { hit, others } }: { family: Family }) {
  const t = useT();
  const name = useName(hit);
  const drawing = useLookup(s => s.drawings.get(hit.id));
  const anyFormula = useLookup(s => s.answer?.formula === null);
  return (
    <ListBoxItem id={hit.id} textValue={name} className="lookup-compound">
      <span className="lookup-thumb" aria-hidden="true">
        {drawing ? <Structure candidate={drawing} label="" maxScale={0.7} /> : null}
      </span>
      <span className="lookup-text">
        <Text slot="label" className="lookup-name">
          {name}
        </Text>
        <Text slot="description">
          {t("lookup.fit", { n: paired(hit), m: hit.lines.length })}
          {hit.mean === null ? null : <span className="soft">, {t("lookup.meanShort", { mean: ppm(hit.mean) })}</span>}
        </Text>
        <span className="small soft">
          <Kind source={hit.source} />{" "}
          {[
            ...(anyFormula ? [prettyFormula(hit.formula)] : []),
            ...(others.length > 0 ? [t("lookup.more", { n: others.length })] : []),
          ].join(", ")}
        </span>
      </span>
    </ListBoxItem>
  );
}

interface Row {
  at: number;
  signal: LookupSignal | null;
  reference: LookupReference | null;
  /** Positions of the carbons with this shift; equivalent ones share a row, as they share a signal. */
  atoms: number[];
  carbons: number;
  deviation: number | null;
  tolerance: number | null;
}

function rowsOf(hit: LookupHit): Row[] {
  const rows: Row[] = hit.lines.map(l => ({
    ...l,
    at: l.signal.shift,
    atoms: l.reference?.atom ? [l.reference.atom] : [],
    carbons: 1,
  }));
  for (const reference of hit.missing) {
    const same = rows.find(
      r => r.reference?.shift === reference.shift && r.reference.hydrogens === reference.hydrogens,
    );
    if (same) {
      same.carbons += 1;
      if (reference.atom) same.atoms.push(reference.atom);
    } else {
      const atoms = reference.atom ? [reference.atom] : [];
      rows.push({ at: reference.shift, signal: null, reference, atoms, carbons: 1, deviation: null, tolerance: null });
    }
  }
  return rows.sort((a, b) => b.at - a.at);
}

function Detail({ family: { hit, others }, predictor }: { family: Family; predictor: string | null }) {
  const t = useT();
  const name = useName(hit);
  const drawing = useLookup(s => s.drawings.get(hit.id));
  const rows = useMemo(() => rowsOf(hit), [hit]);
  // Counted from 1 in the order of the SMILES, as in the database.
  const [atom, setAtom] = useState<number | null>(null);
  const lit = rows.find(r => atom !== null && r.atoms.includes(atom));
  const unseen = useMemo(() => rows.filter(r => r.signal === null), [rows]);
  const shifts = rows.flatMap(r => (r.reference ? [r.reference] : []));
  const unsure = shifts.filter(r => r.unsure).length;
  const unfit = useMemo(() => new Set(unseen.flatMap(r => r.atoms.map(a => a - 1))), [unseen]);
  return (
    <section className="lookup-detail scroll" aria-label={name}>
      <header>
        <h3 className="selectable">{name}</h3>
        <p>
          {t("lookup.fit", { n: paired(hit), m: hit.lines.length })}
          {hit.mean === null || hit.largest === null
            ? null
            : `, ${t("lookup.mean", { mean: ppm(hit.mean) })}, ${t("lookup.largest", { largest: ppm(hit.largest) })}`}
          {unseen.length > 0 ? `; ${t("lookup.unseen", { n: unseen.length })}` : null}
        </p>
        <p className="small soft">
          {hit.source === "nmrshiftdb"
            ? t("lookup.measuredLong")
            : t("lookup.predictedLong", { predictor: predictor ?? "shiftpred" })}
          {hit.source === "coconut" && /^CNP[\d.]+$/.test(hit.name) ? (
            <>
              {". "}
              <Link to={`https://coconut.naturalproducts.net/compounds/${hit.name}`}>{t("lookup.openCoconut")}</Link>
            </>
          ) : null}
        </p>
        {unsure > 0 ? <p className="small soft">{t("lookup.unsure", { n: unsure, m: shifts.length })}</p> : null}
      </header>
      <Sticks rows={rows} />
      <div className="lookup-pair">
        <table className="lookup-lines" aria-label={t("lookup.lines")}>
          <thead>
            <tr>
              <th scope="col">{t("lookup.signal")}</th>
              <th scope="col">{t("lookup.compound")}</th>
              <th scope="col">{t("lookup.difference")}</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((row, i) => (
              <Pair key={i} row={row} lit={row === lit} onAtom={setAtom} />
            ))}
          </tbody>
        </table>
        <div className="lookup-structure">
          {drawing ? (
            <>
              <Structure
                candidate={drawing}
                label={t("lookup.structure", { name })}
                lit={lit ? new Set(lit.atoms.map(a => a - 1)) : undefined}
                ringed={unfit}
                onAtom={i => setAtom(i === null ? null : i + 1)}
              />
              <p className="small soft">{t("lookup.constitution")}</p>
              {hit.smiles ? null : <p className="small soft">{t("lookup.fromInchi")}</p>}
            </>
          ) : null}
          <p className="small soft selectable lookup-code">{drawing ? hit.inchikey : hit.smiles || hit.inchi}</p>
        </div>
      </div>
      {others.length > 0 ? (
        <p className="small soft selectable lookup-code">
          {t("lookup.moreNames", { names: others.map(o => o.name || o.inchikey).join(", ") })}
        </p>
      ) : null}
    </section>
  );
}

function Pair({ row, lit, onAtom }: { row: Row; lit: boolean; onAtom: (atom: number | null) => void }) {
  const t = useT();
  const { signal, reference, deviation, tolerance } = row;
  const known = signal?.hydrogens ?? null;
  const other = known !== null && reference !== null && reference.hydrogens !== null && reference.hydrogens !== known;
  const kind = (h: number | null) =>
    h === null ? null : <span className={`small ${other ? "attention" : "soft"}`}> {hydrogensName("C", [h])}</span>;
  return (
    <tr
      data-lit={lit || undefined}
      data-alone={signal === null || reference === null || undefined}
      onPointerEnter={() => onAtom(row.atoms[0] ?? null)}
      onPointerLeave={() => onAtom(null)}
    >
      <td>
        {signal ? (
          <>
            {ppm(signal.shift)}
            {kind(signal.hydrogens)}
          </>
        ) : (
          <span className="small">{t("lookup.noSignal")}</span>
        )}
      </td>
      <td>
        {reference ? (
          <>
            {ppm(reference.shift)}
            {kind(reference.hydrogens)}
            {row.carbons > 1 ? <span className="small soft"> ×{row.carbons}</span> : null}
            {other ? <span className="visually-hidden">{t("lookup.otherHydrogens")}</span> : null}
          </>
        ) : (
          <span className="small">{t("lookup.noShift", { n: ppm(tolerance ?? 0, 1) })}</span>
        )}
      </td>
      <td>{deviation === null ? null : difference(deviation)}</td>
    </tr>
  );
}

function difference(deviation: number): string {
  const size = ppm(Math.abs(deviation));
  return Number(size) === 0 ? size : `${deviation < 0 ? "−" : "+"}${size}`;
}

/** Both lists as sticks on one axis: whether two spectra agree is seen faster than read. */
function Sticks({ rows }: { rows: readonly Row[] }) {
  const t = useT();
  const all = rows.flatMap(r => [r.signal?.shift, r.reference?.shift].filter(s => s !== undefined));
  const high = Math.ceil((Math.max(...all) + 6) / 20) * 20;
  const low = Math.min(0, Math.floor((Math.min(...all) - 6) / 20) * 20);
  const x = (shift: number) => ((high - shift) / (high - low)) * 1000;
  const ticks = Array.from({ length: (high - low) / 20 + 1 }, (_, i) => low + i * 20);
  return (
    <svg
      className="lookup-sticks"
      viewBox="0 0 1000 96"
      preserveAspectRatio="none"
      role="img"
      aria-label={t("lookup.sticks")}
    >
      {rows.map((r, i) => (
        <g key={i} data-alone={r.signal === null || r.reference === null || undefined}>
          {r.signal ? <path className="lookup-stick" d={`M${x(r.signal.shift).toFixed(1)} 44V6`} /> : null}
          {r.reference ? <path className="lookup-stick below" d={`M${x(r.reference.shift).toFixed(1)} 52V90`} /> : null}
        </g>
      ))}
      <path className="lookup-axis" d="M0 48H1000" />
      {ticks.map(tick => (
        <path key={tick} className="lookup-axis" d={`M${x(tick).toFixed(1)} 45V51`} />
      ))}
    </svg>
  );
}
